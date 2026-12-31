use super::*;

/// Puts a short wire on pin `pin` of component `idx`, pointing away from the part, and names its end `text` (the sample generators
/// connect everything by net labels).
fn label(s: &mut sch_core::Schematic, idx: usize, pin: &str, text: &str) {
    let (_, pt) = s.components[idx].pins().into_iter().find(|(n, _)| n == pin).unwrap_or_else(|| panic!("pin {pin}"));
    let c = s.components[idx].pos;
    let (dx, dy) = (pt.0 - c.0, pt.1 - c.1);
    let end = if dx.abs() >= dy.abs() { (pt.0 + 3 * dx.signum(), pt.1) } else { (pt.0, pt.1 + 3 * dy.signum()) };
    s.wires.push(Wire { a: pt, b: end });
    s.labels.push(sch_core::Label { pos: end, text: text.into() });
}

/// The same for a pin of an IC taller than wide, whose corner pins `label` would lead up and down over the others: straight out of the side
/// the pin is on.
fn label_ic(s: &mut sch_core::Schematic, idx: usize, pin: &str, text: &str) {
    let (_, pt) = s.components[idx].pins().into_iter().find(|(n, _)| n == pin).unwrap_or_else(|| panic!("pin {pin}"));
    let c = s.components[idx].pos;
    let half = s.components[idx].pins().iter().map(|(_, p)| (p.0 - c.0).abs()).max().unwrap_or(0);
    if (pt.0 - c.0).abs() < half {
        return label(s, idx, pin, text);
    }
    let end = (pt.0 + 3 * (pt.0 - c.0).signum(), pt.1);
    s.wires.push(Wire { a: pt, b: end });
    s.labels.push(sch_core::Label { pos: end, text: text.into() });
}

/// Generates docs/examples/rlc_board.pcbjson from the RLC example schematic:
/// `cargo test -p app write_example_board -- --ignored`
#[test]
#[ignore]
fn write_example_board() {
    use pcb_core::{Pad, Zone};
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
    let mut app = App::default();
    app.sch.load_path(root.join("rlc_pulse.schjson"));
    app.board_ed.import_from_schematic(&app.sch);
    let b = &mut app.board_ed.board;
    b.name = "rlc".into();
    b.set_rect_outline(0.0, 0.0, 40.0, 25.0);
    for (r, x, y, rot) in [("V1", 6.0, 14.0, 0), ("R1", 16.0, 18.0, 0), ("L1", 25.0, 18.0, 0), ("C1", 33.0, 12.0, 3)] {
        b.place_part(r, Point::new(x, y), rot);
    }
    let pad = |b: &pcb_core::Board, r: &str, pin: &str| b.pads.iter().find(|p| p.refdes == r && p.pin == pin).map(|p: &Pad| p.pos).unwrap();
    let route = |b: &mut pcb_core::Board, side: Side, pts: &[Point]| {
        for w in pts.windows(2) {
            b.tracks.push(Track { side, a: w[0], b: w[1], width: 0.4 });
        }
    };
    let (v_p, v_m) = (pad(b, "V1", "+"), pad(b, "V1", "-"));
    let (r1, r2) = (pad(b, "R1", "1"), pad(b, "R1", "2"));
    let (l1, l2) = (pad(b, "L1", "1"), pad(b, "L1", "2"));
    let (c1, c2) = (pad(b, "C1", "1"), pad(b, "C1", "2"));
    route(b, Side::Top, &[v_p, Point::new(v_p.x, r1.y), r1]);
    route(b, Side::Top, &[r2, l1]);
    route(b, Side::Top, &[l2, Point::new(c1.x, l2.y), c1]);
    // GND: C1.2 reaches the bottom pour through a via, V1.- is a through-hole pad
    b.vias.push(pcb_core::Via { pos: Point::new(c2.x, c2.y - 1.8), diameter: 0.8, drill: 0.4, net: String::new() });
    route(b, Side::Top, &[c2, Point::new(c2.x, c2.y - 1.8)]);
    let _ = v_m;
    b.zones.push(Zone::new("GND", Side::Bottom, vec![Point::new(2.0, 2.0), Point::new(38.0, 2.0), Point::new(38.0, 23.0), Point::new(2.0, 23.0)]));
    b.holes.push(pcb_core::Hole::new(Point::new(3.0, 3.0), 3.0));
    b.holes.push(pcb_core::Hole::new(Point::new(37.0, 3.0), 3.0));
    let v = pcb_core::drc::check(b);
    println!("DRC: {v:?}");
    std::fs::write(root.join("rlc_board.pcbjson"), serde_json::to_string_pretty(&*b).unwrap()).unwrap();
}

/// Generates docs/examples/six_layer_stackup.pcbjson, a six-layer board with a layer table (`pcb_core::layerstack`): ground pours on
/// In1 and In4, a 50 ohm track on the top and one on In2 (between In1, next to it, and In4, past In3: off the middle), each as wide
/// as the field solver says for its layer. `cargo test -p app write_stackup_board -- --ignored`
#[test]
#[ignore]
fn write_stackup_board() {
    use pcb_core::Zone;
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
    let mut b = pcb_core::Board::new("six_layer_stackup", 40.0, 25.0);
    b.inner_layers = 4;
    b.layer_stack = Some(pcb_core::layerstack::LayerStack::typical(6));
    for side in [Side::Inner(1), Side::Inner(4)] {
        // (no net: a pour of a net that touches nothing of it would be dropped as an island)
        b.zones.push(Zone::new("", side, vec![Point::new(1.0, 1.0), Point::new(39.0, 1.0), Point::new(39.0, 24.0), Point::new(1.0, 24.0)]));
    }
    for (side, y) in [(Side::Top, 8.0), (Side::Inner(2), 17.0)] {
        let (kind, s) = b.stackup_on(side);
        let w = pcb_core::fieldsolve::width_for(&s, &pcb_core::fieldsolve::Section::single(kind, 0.0), 50.0).unwrap();
        let w = (w * 1000.0).round() / 1000.0;
        println!("{side:?}: {w} mm for 50 ohm");
        b.tracks.push(Track { side, a: Point::new(5.0, y), b: Point::new(35.0, y), width: w });
    }
    std::fs::write(root.join("six_layer_stackup.pcbjson"), serde_json::to_string_pretty(&b).unwrap()).unwrap();
}

/// Writes docs/examples/divider_tolerance.schjson: `cargo test -p app write_divider_example -- --ignored`
#[test]
#[ignore]
fn write_divider_example() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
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

/// Writes docs/examples/li_ion_charger.schjson: `cargo test -p app write_charger_example -- --ignored`
#[test]
#[ignore]
fn write_charger_example() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
    let app = App::default();
    let lib = &app.sch.library;
    let tp = lib.iter().find(|d| d.name == "TP4056").expect("TP4056 is bundled");
    let mut s = sch_core::Schematic::default();
    let label = |s: &mut sch_core::Schematic, comp: usize, pin: &str, text: &str| {
        let at = s.components[comp].pins().into_iter().find(|p| p.0 == pin).unwrap().1;
        s.labels.push(sch_core::Label { pos: at, text: text.into() });
    };
    let v = s.add(Kind::VSource, (0, 0), 0);
    s.components[v].value = "5".into();
    label(&mut s, v, "+", "VIN");
    label(&mut s, v, "-", "GND");
    let u = s.add_custom(tp.symbol(), &tp.default_value(), &tp.footprint_name(), (30, 0), 0);
    for (pin, net) in [("1", "GND"), ("2", "PROG"), ("3", "GND"), ("4", "VIN"), ("5", "BAT"), ("6", "STDBY"), ("7", "CHRG"), ("8", "VIN")] {
        label(&mut s, u, pin, net);
    }
    let rp = s.add(Kind::Resistor, (30, 22), 0);
    s.components[rp].value = "6k".into();
    label(&mut s, rp, "1", "PROG");
    label(&mut s, rp, "2", "GND");
    let cell = s.add(Kind::Capacitor, (56, 0), 1);
    s.components[cell].value = "470u IC=2.6 ESR=0.5".into();
    label(&mut s, cell, "1", "BAT");
    label(&mut s, cell, "2", "GND");
    for (k, (net, name)) in [("CHRG", "充電中"), ("STDBY", "充電完了")].iter().enumerate() {
        let y = 14 + 12 * k as i32;
        let r = s.add(Kind::Resistor, (70, y), 0);
        let d = s.add(Kind::Led, (84, y), 0);
        s.components[r].value = "1k".into();
        label(&mut s, r, "1", "VIN");
        let tag = format!("A{k}");
        label(&mut s, r, "2", &tag);
        label(&mut s, d, "A", &tag);
        label(&mut s, d, "K", net);
        let _ = name;
    }
    std::fs::write(root.join("li_ion_charger.schjson"), serde_json::to_string_pretty(&s).unwrap()).unwrap();
}

/// Writes docs/examples/li_ion_cell_charge.schjson: the TP4056 charger sample with the 470 uF stand-in replaced
/// by the 18650 cell model (starts at 20 %): `cargo test -p app write_cell_charge_example -- --ignored`
#[test]
#[ignore]
fn write_cell_charge_example() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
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
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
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
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
    let app = App::default();
    let tp = app.sch.library.iter().find(|d| d.name == "TP5100").expect("TP5100 is bundled");
    let mut s = sch_core::Schematic::default();
    let label = |s: &mut sch_core::Schematic, comp: usize, pin: &str, text: &str| {
        let at = s.components[comp].pins().into_iter().find(|p| p.0 == pin).unwrap().1;
        s.labels.push(sch_core::Label { pos: at, text: text.into() });
    };
    let v = s.add(Kind::VSource, (0, 0), 0);
    s.components[v].value = "9".into();
    label(&mut s, v, "+", "VIN");
    label(&mut s, v, "-", "GND");
    let cin = s.add(Kind::Capacitor, (10, 0), 1);
    s.components[cin].value = "10u".into();
    label(&mut s, cin, "1", "VIN");
    label(&mut s, cin, "2", "GND");
    let u = s.add_custom(tp.symbol(), &tp.default_value(), &tp.footprint_name(), (34, 0), 0);
    for (pin, net) in [("1", "VIN"), ("2", "LX"), ("7", "GND"), ("8", "VS"), ("9", "BAT"), ("10", "VREG"), ("11", "GND"), ("12", "RTRICK"), ("14", "STDBY"), ("15", "CHRG")] {
        label(&mut s, u, pin, net);
    }
    // the inductor and the catch diode of the buck stage, and the current sense resistor
    let l = s.add(Kind::Inductor, (52, -8), 0);
    s.components[l].value = "10u".into();
    label(&mut s, l, "1", "LX");
    label(&mut s, l, "2", "VS");
    let d = s.add(Kind::Diode, (52, 6), 1);
    s.components[d].value = "1N5817".into();
    label(&mut s, d, "A", "GND");
    label(&mut s, d, "K", "LX");
    let rs = s.add(Kind::Resistor, (66, -8), 0);
    s.components[rs].value = "0.1".into();
    label(&mut s, rs, "1", "VS");
    label(&mut s, rs, "2", "BAT");
    let cell = s.add(Kind::Capacitor, (80, 0), 1);
    s.components[cell].value = "470u IC=2.6 ESR=0.5".into();
    label(&mut s, cell, "1", "BAT");
    label(&mut s, cell, "2", "GND");
    let creg = s.add(Kind::Capacitor, (10, 16), 1);
    s.components[creg].value = "100n".into();
    label(&mut s, creg, "1", "VREG");
    label(&mut s, creg, "2", "GND");
    let rt = s.add(Kind::Resistor, (22, 16), 1);
    s.components[rt].value = "50k".into();
    label(&mut s, rt, "1", "RTRICK");
    label(&mut s, rt, "2", "GND");
    for (k, net) in ["CHRG", "STDBY"].iter().enumerate() {
        let y = 22 + 12 * k as i32;
        let r = s.add(Kind::Resistor, (44, y), 0);
        let d = s.add(Kind::Led, (58, y), 0);
        s.components[r].value = "1k".into();
        label(&mut s, r, "1", "VIN");
        let tag = format!("A{k}");
        label(&mut s, r, "2", &tag);
        label(&mut s, d, "A", &tag);
        label(&mut s, d, "K", net);
    }
    std::fs::write(root.join("tp5100_charger.schjson"), serde_json::to_string_pretty(&s).unwrap()).unwrap();
}

/// Writes docs/examples/ip2332_charger.schjson: `cargo test -p app write_ip2332_example -- --ignored`
#[test]
#[ignore]
fn write_ip2332_example() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
    let app = App::default();
    let ip = app.sch.library.iter().find(|d| d.name == "IP2332").expect("IP2332 is bundled");
    let mut s = sch_core::Schematic::default();
    let label = |s: &mut sch_core::Schematic, comp: usize, pin: &str, text: &str| {
        let at = s.components[comp].pins().into_iter().find(|p| p.0 == pin).unwrap().1;
        s.labels.push(sch_core::Label { pos: at, text: text.into() });
    };
    let v = s.add(Kind::VSource, (0, 0), 0);
    s.components[v].value = "5".into();
    label(&mut s, v, "+", "VIN");
    label(&mut s, v, "-", "GND");
    let cin = s.add(Kind::Capacitor, (10, 0), 1);
    s.components[cin].value = "10u".into();
    label(&mut s, cin, "1", "VIN");
    label(&mut s, cin, "2", "GND");
    let u = s.add_custom(ip.symbol(), &ip.default_value(), &ip.footprint_name(), (34, 0), 0);
    for (pin, net) in [("8", "VIN"), ("6", "LX"), ("5", "BAT"), ("7", "GND"), ("1", "NTC"), ("2", "ISET"), ("4", "LED1"), ("3", "LED2")] {
        label(&mut s, u, pin, net);
    }
    let l = s.add(Kind::Inductor, (52, -8), 0);
    s.components[l].value = "2.2u".into();
    label(&mut s, l, "1", "LX");
    label(&mut s, l, "2", "BAT");
    let cout = s.add(Kind::Capacitor, (64, 0), 1);
    s.components[cout].value = "10u".into();
    label(&mut s, cout, "1", "BAT");
    label(&mut s, cout, "2", "GND");
    let cell = s.add(Kind::Capacitor, (76, 0), 1);
    s.components[cell].value = "470u IC=2.6 ESR=0.1".into();
    label(&mut s, cell, "1", "BAT");
    label(&mut s, cell, "2", "GND");
    let riset = s.add(Kind::Resistor, (10, 16), 1);
    s.components[riset].value = "4.3k".into();
    label(&mut s, riset, "1", "ISET");
    label(&mut s, riset, "2", "GND");
    let rntc = s.add(Kind::Resistor, (22, 16), 1);
    s.components[rntc].value = "10k".into();
    label(&mut s, rntc, "1", "NTC");
    label(&mut s, rntc, "2", "GND");
    // LED1 is a constant-current output (no resistor), LED2 needs one
    let d1 = s.add(Kind::Led, (48, 18), 0);
    label(&mut s, d1, "A", "LED1");
    label(&mut s, d1, "K", "GND");
    let r2 = s.add(Kind::Resistor, (48, 30), 0);
    s.components[r2].value = "2k".into();
    label(&mut s, r2, "1", "LED2");
    label(&mut s, r2, "2", "A2");
    let d2 = s.add(Kind::Led, (62, 30), 0);
    label(&mut s, d2, "A", "A2");
    label(&mut s, d2, "K", "GND");
    std::fs::write(root.join("ip2332_charger.schjson"), serde_json::to_string_pretty(&s).unwrap()).unwrap();
}

/// Writes scratch boards (imported + auto-placed + auto-routed) for looking at the 3D view:
/// `cargo test -p app write_3d_demos -- --ignored`
#[test]
#[ignore]
fn write_3d_demos() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
    let dir = std::env::temp_dir().join("claude");
    std::fs::create_dir_all(&dir).unwrap();
    for name in ["opamp_amp", "regulator_led", "bridge_rectifier", "ne555_blinker"] {
        let mut app = App::default();
        app.sch.load_path(root.join(format!("{name}.schjson")));
        app.board_ed.import_from_schematic(&app.sch);
        app.board_ed.autoplace();
        app.board_ed.autoroute_now(None);
        std::fs::write(dir.join(format!("3d_{name}.pcbjson")), serde_json::to_string_pretty(&app.board_ed.board).unwrap()).unwrap();
        println!("{name}: {} parts", app.board_ed.board.parts.len());
    }
}

/// Writes a scratch board with parts on both sides (not part of the repository):
/// `cargo test -p app write_bottom_demo -- --ignored`
#[test]
#[ignore]
fn write_bottom_demo() {
    let mut app = App::default();
    app.sch.load_path(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples/rlc_pulse.schjson"));
    app.board_ed.import_from_schematic(&app.sch);
    let b = &mut app.board_ed.board;
    b.name = "bottom".into();
    b.set_rect_outline(0.0, 0.0, 40.0, 25.0);
    for (r, x, y, rot) in [("V1", 6.0, 14.0, 0), ("R1", 16.0, 18.0, 0), ("L1", 25.0, 18.0, 0), ("C1", 33.0, 12.0, 3)] {
        b.place_part(r, Point::new(x, y), rot);
    }
    b.flip_part("L1");
    b.flip_part("C1");
    let dir = std::env::temp_dir().join("claude");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("bottom_demo.pcbjson"), serde_json::to_string_pretty(&*b).unwrap()).unwrap();
}

/// Generates docs/examples/buck_converter.schjson (12 V -> BUCK_DEMO -> 5 V):
/// `cargo test -p app write_buck_example -- --ignored`
#[test]
#[ignore]
fn write_buck_example() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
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
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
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
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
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
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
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

/// Generates docs/examples/amp_clipping.schjson: the op-amp amplifier (gain 11) with a 0.4 V, 1 kHz sine, which is more than the
/// 5 V supply allows at the output, so the wave is clipped: `cargo test -p app write_amp_clipping_example -- --ignored`
#[test]
#[ignore]
fn write_amp_clipping_example() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
    let mut s: sch_core::Schematic = serde_json::from_str(&std::fs::read_to_string(root.join("opamp_amp.schjson")).unwrap()).unwrap();
    s.components.iter_mut().find(|c| c.refdes == "V1").unwrap().value = "SIN(0 0.4 1k)".into();
    std::fs::write(root.join("amp_clipping.schjson"), serde_json::to_string_pretty(&s).unwrap()).unwrap();
}

/// Generates docs/examples/loop_cap_load.schjson: `series_regulator` with C5 = 10 uF on VOUT and R2 = 100 ohm as the load, a regulator whose
/// feedback loop has too little phase margin: `cargo test -p app write_loop_cap_load_example -- --ignored`
#[test]
#[ignore]
fn write_loop_cap_load_example() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
    let mut s: sch_core::Schematic = serde_json::from_str(&std::fs::read_to_string(root.join("series_regulator.schjson")).unwrap()).unwrap();
    s.components.iter_mut().find(|c| c.refdes == "R2").unwrap().value = "100".into();
    let c = s.add(Kind::Capacitor, (60, 40), 1);
    s.components[c].value = "10u".into();
    let (p1, p2) = (s.components[c].pins()[0].1, s.components[c].pins()[1].1);
    s.labels.push(sch_core::Label { pos: p1, text: "VOUT".into() });
    s.labels.push(sch_core::Label { pos: p2, text: "GND".into() });
    std::fs::write(root.join("loop_cap_load.schjson"), serde_json::to_string_pretty(&s).unwrap()).unwrap();
}

/// Generates docs/examples/rlc_poles.schjson: a 10 ohm / 1 mH / 1 uF low-pass (AC source 1 V) whose pair of complex poles is at
/// 5.03 kHz with Q = 3.16, for the poles-and-zeros section: `cargo test -p app write_rlc_poles_example -- --ignored`
#[test]
#[ignore]
fn write_rlc_poles_example() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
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
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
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

/// Generates docs/examples/capacitor_basics.schjson for the capacitor lesson: a 5 V triangle wave (1 ms up, 1 ms down) through a
/// 10 ohm sense resistor into C1 = 1 uF (the current is C*dV/dt = +-5 mA), and a 5 V step through R2 = 1 kohm into C2 = 1 uF
/// (tau = 1 ms): `cargo test -p app write_capacitor_basics_example -- --ignored`
#[test]
#[ignore]
fn write_capacitor_basics_example() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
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
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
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
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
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
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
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
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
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
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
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
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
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
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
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
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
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
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
    let mut s = sch_core::Schematic::default();
    let part = |s: &mut sch_core::Schematic, kind: Kind, x: i32, y: i32, value: &str, a: &str, b: &str| {
        let i = s.add(kind, (x, y), 1);
        s.components[i].value = value.into();
        label(s, i, "1", a);
        label(s, i, "2", b);
    };
    let v = s.add(Kind::VSource, (0, 0), 0);
    s.components[v].value = "PULSE(0 5 0.5m 1u 1u 20m 40m)".into();
    label(&mut s, v, "+", "DRV1");
    label(&mut s, v, "-", "GND");
    part(&mut s, Kind::Resistor, 20, 0, "70", "DRV1", "C1");
    part(&mut s, Kind::Inductor, 36, 0, "100m", "C1", "GND");
    let v = s.add(Kind::VSource, (0, 24), 0);
    s.components[v].value = "PULSE(0 5 0.5m 1u 1u 20m 40m)".into();
    label(&mut s, v, "+", "DRV2");
    label(&mut s, v, "-", "GND");
    part(&mut s, Kind::Resistor, 20, 24, "47", "DRV2", "S2");
    part(&mut s, Kind::Resistor, 36, 24, "70", "S2", "C2");
    part(&mut s, Kind::Inductor, 52, 24, "100m", "C2", "GND");
    std::fs::write(root.join("relay_basics.schjson"), serde_json::to_string_pretty(&s).unwrap()).unwrap();
}

/// Generates docs/examples/crystal_q.schjson for the crystal "face" lesson: the same 1 V source feeds a 16 MHz crystal (Y1) into
/// 50 ohm (R1), and an ordinary LC series resonator (L1 1 uH, C1 98.9 pF, loss R2 1 ohm) into a 1 ohm load (R3), for comparing Q:
/// `cargo test -p app write_crystal_q_example -- --ignored`
#[test]
#[ignore]
fn write_crystal_q_example() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
    let def = part_lib::EXAMPLES.iter().map(|(_, t)| serde_json::from_str::<part_lib::PartDef>(t).unwrap()).find(|d| d.name == "XTAL_16MHz_3225").unwrap();
    let mut s = sch_core::Schematic::default();
    let part = |s: &mut sch_core::Schematic, kind: Kind, x: i32, y: i32, value: &str, a: &str, b: &str| {
        let i = s.add(kind, (x, y), 1);
        s.components[i].value = value.into();
        label(s, i, "1", a);
        label(s, i, "2", b);
    };
    let v = s.add(Kind::VSource, (0, 0), 0);
    s.components[v].value = "SIN(0 1 16Meg) AC 1".into();
    label(&mut s, v, "+", "IN");
    label(&mut s, v, "-", "GND");
    let y = s.add_custom(def.symbol(), &def.default_value(), &def.footprint_name(), (20, 0), 0);
    label(&mut s, y, "1", "IN");
    label(&mut s, y, "3", "OUTX");
    label(&mut s, y, "2", "GND");
    label(&mut s, y, "4", "GND");
    part(&mut s, Kind::Resistor, 40, 0, "50", "OUTX", "GND");
    part(&mut s, Kind::Inductor, 20, 28, "1u", "IN", "N1");
    part(&mut s, Kind::Capacitor, 36, 28, "98.9p", "N1", "N2");
    part(&mut s, Kind::Resistor, 52, 28, "1", "N2", "OUTL");
    part(&mut s, Kind::Resistor, 68, 28, "1", "OUTL", "GND");
    std::fs::write(root.join("crystal_q.schjson"), serde_json::to_string_pretty(&s).unwrap()).unwrap();
}

/// Generates docs/examples/transformer_basics.schjson for the transformer lesson: V1 (100 V rms, 50 Hz) -> R2 = 1 ohm (primary
/// current sense) -> the 100 V : 12 V, 5 VA transformer T1, load R1 on the secondary (1 Mohm = no load at first):
/// `cargo test -p app write_transformer_basics_example -- --ignored`
#[test]
#[ignore]
fn write_transformer_basics_example() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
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
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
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
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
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
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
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
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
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
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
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
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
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
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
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

/// Generates docs/examples/logic_basics.schjson for the logic IC lesson: a slow triangle wave (0 - 5 V in 5 ms) with 0.4 V of 50 kHz
/// noise on top (V1 + V2) goes to a 74HC04 inverter (U1, gate 1) and a 74HC14 Schmitt inverter (U2, gate 1); gate 2 of U1 has its
/// input on GND and drives an LED through R1 = 330 ohm: `cargo test -p app write_logic_basics_example -- --ignored`
#[test]
#[ignore]
fn write_logic_basics_example() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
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

/// `label`, but the stub leaves a pin on the left or right of a part sideways whatever the part's proportions (`label` goes by the
/// longer offset from the centre, and on a tall IC the stubs of its side pins ran up through the next pins).
fn side_label(s: &mut sch_core::Schematic, idx: usize, pin: &str, text: &str) {
    let (_, pt) = s.components[idx].pins().into_iter().find(|(n, _)| n == pin).unwrap_or_else(|| panic!("pin {pin}"));
    let c = s.components[idx].pos;
    let dx = pt.0 - c.0;
    let end = if dx.abs() >= 2 { (pt.0 + 3 * dx.signum(), pt.1) } else { (pt.0, pt.1 + 3 * (pt.1 - c.1).signum()) };
    s.wires.push(Wire { a: pt, b: end });
    s.labels.push(sch_core::Label { pos: end, text: text.into() });
}

/// The live logic samples (`schematic/live_logic.rs`): a 5 V supply V1 on VCC / GND, and a library part placed by name.
fn live_base() -> (sch_core::Schematic, impl Fn(&mut sch_core::Schematic, &str, (i32, i32)) -> usize) {
    let mut s = sch_core::Schematic::default();
    let v1 = s.add(Kind::VSource, (0, 0), 0);
    s.components[v1].value = "5".into();
    side_label(&mut s, v1, "+", "VCC");
    side_label(&mut s, v1, "-", "GND");
    let place = |s: &mut sch_core::Schematic, name: &str, at: (i32, i32)| {
        let d = part_lib::EXAMPLES.iter().map(|(_, t)| serde_json::from_str::<part_lib::PartDef>(t).unwrap()).find(|d| d.name == name).unwrap();
        s.add_custom(one_block(d.symbol()), &d.default_value(), &d.footprint_name(), at, 0)
    };
    (s, place)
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

/// Generates docs/examples/shift_register.schjson and traffic_light.schjson: `cargo test -p app write_live_logic_more_examples -- --ignored`
#[test]
#[ignore]
fn write_live_logic_more_examples() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
    std::fs::write(root.join("shift_register.schjson"), serde_json::to_string_pretty(&shift_register_schematic()).unwrap()).unwrap();
    std::fs::write(root.join("traffic_light.schjson"), serde_json::to_string_pretty(&traffic_light_schematic()).unwrap()).unwrap();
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
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
    std::fs::write(root.join("dual_opamp.schjson"), serde_json::to_string_pretty(&dual_opamp_schematic()).unwrap()).unwrap();
}

/// The two units of one LM358 work at once (Q6): at the sine's peak (0.25 ms) OUTA is 2 x 0.5 V and OUTB -0.5 V; the ERC sees one
/// part U1 (no duplicate), the board one footprint.
#[test]
fn the_dual_opamp_sample_runs_both_units() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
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

#[test]
fn live_logic_more_samples_are_what_the_generator_makes() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
    for (file, made) in [("shift_register", shift_register_schematic()), ("traffic_light", traffic_light_schematic())] {
        let s: sch_core::Schematic = serde_json::from_str(&std::fs::read_to_string(root.join(format!("{file}.schjson"))).unwrap()).unwrap();
        assert_eq!(s, made, "regenerate with write_live_logic_more_examples");
    }
}

/// Generates docs/examples/seg7_counter.schjson: `cargo test -p app write_seg7_counter_example -- --ignored`
#[test]
#[ignore]
fn write_seg7_counter_example() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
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
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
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

/// Generates docs/examples/speaker_basics.schjson for the speaker / buzzer lesson: each is driven by its own 1 V AC source, so that
/// I(V1) and I(V2) tell the impedance (1 V / current). V1 -> an 8 ohm speaker: voice coil R1 8 ohm + L1 0.1 mH in series with the
/// mechanical resonance (R2 24 ohm || L2 2.12 mH || C1 33 uF, about 600 Hz). V2 -> a piezo buzzer: C2 15 nF in parallel with the series
/// resonance R3 1 kohm + L3 0.53 H + C3 3 nF (about 4 kHz): `cargo test -p app write_speaker_basics_example -- --ignored`
#[test]
#[ignore]
fn write_speaker_basics_example() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
    let mut s = sch_core::Schematic::default();
    let v1 = s.add(Kind::VSource, (0, 0), 0);
    s.components[v1].value = "0 AC 1".into();
    label(&mut s, v1, "+", "SPIN");
    label(&mut s, v1, "-", "GND");
    let v2 = s.add(Kind::VSource, (0, 30), 0);
    s.components[v2].value = "0 AC 1".into();
    label(&mut s, v2, "+", "PZIN");
    label(&mut s, v2, "-", "GND");
    let part = |s: &mut sch_core::Schematic, kind: Kind, x: i32, y: i32, value: &str, a: &str, b: &str| {
        let i = s.add(kind, (x, y), 1);
        s.components[i].value = value.into();
        label(s, i, "1", a);
        label(s, i, "2", b);
    };
    // the speaker
    part(&mut s, Kind::Resistor, 20, 0, "8", "SPIN", "SP1");
    part(&mut s, Kind::Inductor, 36, 0, "0.1m", "SP1", "SPM");
    part(&mut s, Kind::Resistor, 52, 0, "24", "SPM", "GND");
    part(&mut s, Kind::Inductor, 68, 0, "2.12m", "SPM", "GND");
    part(&mut s, Kind::Capacitor, 84, 0, "33u", "SPM", "GND");
    // the piezo buzzer
    part(&mut s, Kind::Capacitor, 20, 30, "15n", "PZIN", "GND");
    part(&mut s, Kind::Resistor, 36, 30, "1k", "PZIN", "PZ1");
    part(&mut s, Kind::Inductor, 52, 30, "0.53", "PZ1", "PZ2");
    part(&mut s, Kind::Capacitor, 68, 30, "3n", "PZ2", "GND");
    std::fs::write(root.join("speaker_basics.schjson"), serde_json::to_string_pretty(&s).unwrap()).unwrap();
}

/// Generates docs/examples/varistor_basics.schjson for the varistor lesson: V1 (12 V) -> R1 = 10 ohm -> node M with the varistor RV1
/// (DC sweep of V1 shows the clamping); V2 (a 100 V, 100 us surge) -> 10 ohm (R2) -> load R3 = 1 kohm (node A, unprotected) and ->
/// 10 ohm (R4) -> load R5 = 1 kohm with the varistor RV2 across it (node B): `cargo test -p app write_varistor_basics_example -- --ignored`
#[test]
#[ignore]
fn write_varistor_basics_example() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
    let def = part_lib::EXAMPLES.iter().map(|(_, t)| serde_json::from_str::<part_lib::PartDef>(t).unwrap()).find(|d| d.name == "MOV_14V").unwrap();
    let mut s = sch_core::Schematic::default();
    let part = |s: &mut sch_core::Schematic, kind: Kind, x: i32, y: i32, value: &str, a: &str, b: &str| {
        let i = s.add(kind, (x, y), 1);
        s.components[i].value = value.into();
        label(s, i, "1", a);
        label(s, i, "2", b);
    };
    let mov = |s: &mut sch_core::Schematic, x: i32, y: i32, a: &str, b: &str| {
        let i = s.add_custom(def.symbol(), &def.default_value(), &def.footprint_name(), (x, y), 1);
        label(s, i, "1", a);
        label(s, i, "2", b);
    };
    let v1 = s.add(Kind::VSource, (0, 0), 0);
    s.components[v1].value = "12".into();
    label(&mut s, v1, "+", "RAIL");
    label(&mut s, v1, "-", "GND");
    part(&mut s, Kind::Resistor, 20, 0, "10", "RAIL", "M");
    mov(&mut s, 36, 0, "M", "GND");
    let v2 = s.add(Kind::VSource, (0, 30), 0);
    s.components[v2].value = "PULSE(0 100 1m 10u 10u 100u 5m)".into();
    label(&mut s, v2, "+", "SURGE");
    label(&mut s, v2, "-", "GND");
    part(&mut s, Kind::Resistor, 20, 30, "10", "SURGE", "A");
    part(&mut s, Kind::Resistor, 36, 30, "1k", "A", "GND");
    part(&mut s, Kind::Resistor, 20, 50, "10", "SURGE", "B");
    part(&mut s, Kind::Resistor, 36, 50, "1k", "B", "GND");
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
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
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
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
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
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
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
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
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
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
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
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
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
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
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
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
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
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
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
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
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
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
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
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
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
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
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
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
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
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
    let save = |s: &sch_core::Schematic, name: &str| std::fs::write(root.join(format!("{name}.schjson")), serde_json::to_string_pretty(s).unwrap()).unwrap();
    let mut s = sch_core::Schematic::default();
    foundation_source(&mut s, 0, "5", "IN", None);
    foundation_resistor(&mut s, 20, "1k", "IN", "MID", None);
    foundation_resistor(&mut s, 36, "1k", "MID", "GND", None);
    foundation_resistor(&mut s, 52, "10k", "IN", "GND", None);
    save(&s, "basics_current");

    let mut s = sch_core::Schematic::default();
    foundation_source(&mut s, 0, "5", "IN", None);
    foundation_resistor(&mut s, 20, "1k", "IN", "MID", None);
    foundation_resistor(&mut s, 36, "1k", "MID", "GND", None);
    foundation_resistor(&mut s, 52, "1G", "MID", "GND", None);
    save(&s, "basics_open");

    let mut s = sch_core::Schematic::default();
    foundation_source(&mut s, 0, "9", "IN", None);
    foundation_resistor(&mut s, 20, "1k", "IN", "A", None);
    foundation_resistor(&mut s, 36, "1k", "A", "GND", None);
    foundation_resistor(&mut s, 52, "2k", "A", "GND", None);
    save(&s, "kirchhoff");

    let mut s = sch_core::Schematic::default();
    foundation_source(&mut s, 0, "10", "IN", None);
    foundation_resistor(&mut s, 20, "1k", "IN", "A", None);
    foundation_resistor(&mut s, 36, "1k", "A", "GND", None);
    foundation_resistor(&mut s, 52, "1k", "A", "GND", Some("RL"));
    foundation_source(&mut s, 80, "1", "TH", Some("VTH"));
    foundation_resistor(&mut s, 100, "1", "TH", "OUT2", Some("RTH"));
    foundation_resistor(&mut s, 116, "1k", "OUT2", "GND", Some("RL2"));
    save(&s, "thevenin");

    // the breadboard and meter lessons (proto_lessons.rs): a divider to measure (MID 2.5 V) and an LED to light and to break into
    let mut s = sch_core::Schematic::default();
    foundation_source(&mut s, 0, "5", "IN", None);
    foundation_resistor(&mut s, 20, "1k", "IN", "MID", None);
    foundation_resistor(&mut s, 36, "1k", "MID", "GND", None);
    foundation_resistor(&mut s, 52, "330", "IN", "LEDA", None);
    let d = s.add(Kind::Led, (68, 0), 1);
    label(&mut s, d, "A", "LEDA");
    label(&mut s, d, "K", "GND");
    save(&s, "proto_basics");
}

/// Generates the two circuits of the AC basics lessons (`lessons/ac_basics.rs`): ac_sine (V1 SIN 10 V peak 50 Hz with R1 1k on AC,
/// beside V2 5 V DC with R2 1k on DC, to compare the heat) and ac_phase (V1 SIN 1 V 1 kHz, R1 1k IN->OUT, C1 159n OUT->GND, whose
/// reactance at 1 kHz is 1k): `cargo test -p app write_ac_basics_examples -- --ignored`
#[test]
#[ignore]
fn write_ac_basics_examples() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
    let save = |s: &sch_core::Schematic, name: &str| std::fs::write(root.join(format!("{name}.schjson")), serde_json::to_string_pretty(s).unwrap()).unwrap();
    let mut s = sch_core::Schematic::default();
    foundation_source(&mut s, 0, "SIN(0 10 50)", "AC", None);
    foundation_resistor(&mut s, 20, "1k", "AC", "GND", None);
    foundation_source(&mut s, 44, "5", "DC", None);
    foundation_resistor(&mut s, 64, "1k", "DC", "GND", None);
    save(&s, "ac_sine");

    let mut s = sch_core::Schematic::default();
    foundation_source(&mut s, 0, "SIN(0 1 1k)", "IN", None);
    foundation_resistor(&mut s, 20, "1k", "IN", "OUT", None);
    let c = s.add(Kind::Capacitor, (36, 0), 1);
    s.components[c].value = "159n".into();
    label(&mut s, c, "1", "OUT");
    label(&mut s, c, "2", "GND");
    save(&s, "ac_phase");
}

/// Generates docs/examples/crystal_response.schjson: the 16 MHz crystal in a 50 ohm line (V1 -> Y1 -> R1 to GND), for the
/// crystal lesson and its AC test: `cargo test -p app write_crystal_example -- --ignored`
#[test]
#[ignore]
fn write_crystal_example() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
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

/// Generates docs/examples/emi_filter.schjson: three noise filters side by side, each fed by 1 V AC through its own
/// resistors. A ferrite bead FB1 (BLM18AG601SN1) between 50 ohm and 50 ohm; a common-mode choke L1 (DLW21SN900SQ2) with
/// both lines side by side (the noise on both wires together, 25 ohm in and out); the same choke L2 carrying a signal out
/// on one line and back on the other (50 ohm on the line, 50 ohm load):
/// `cargo test -p app write_emi_example -- --ignored`
#[test]
#[ignore]
fn write_emi_example() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
    let part = |name: &str| part_lib::EXAMPLES.iter().map(|(_, t)| serde_json::from_str::<part_lib::PartDef>(t).unwrap()).find(|d| d.name == name).unwrap();
    let (bead, choke) = (part("BLM18AG601SN1"), part("DLW21SN900SQ2"));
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
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
    let part = |name: &str| part_lib::EXAMPLES.iter().map(|(_, t)| serde_json::from_str::<part_lib::PartDef>(t).unwrap()).find(|d| d.name == name).unwrap();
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
        let d = part(name);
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
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
    let part = |name: &str| part_lib::EXAMPLES.iter().map(|(_, t)| serde_json::from_str::<part_lib::PartDef>(t).unwrap()).find(|d| d.name == name).unwrap();
    let mut s = sch_core::Schematic::default();
    for (k, name) in ["SRN4018-100M", "SRN6045-100M", "SRR1260-100M"].iter().enumerate() {
        let (x, n) = (k as i32 * 24, k + 1);
        let i = s.add(Kind::ISource, (x, 0), 0);
        s.components[i].value = "PWL(0 0 10u 3 12u 3)".into();
        label(&mut s, i, "+", &format!("IN{n}"));
        label(&mut s, i, "-", "GND");
        let d = part(name);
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
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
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

/// Generates docs/examples/reset_circuit.schjson: the auto-reset of an Arduino board. V1 = 5 V supply, V2 = the DTR line of
/// the USB-serial adapter (high, then low for good at 1 ms), R1 = 10k pull-up of RESET, C1 = 100n coupling DTR to RESET:
/// `cargo test -p app write_reset_example -- --ignored`
#[test]
#[ignore]
fn write_reset_example() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
    let mut s = sch_core::Schematic::default();
    let v1 = s.add(Kind::VSource, (0, 0), 0);
    s.components[v1].value = "5".into();
    label(&mut s, v1, "+", "VCC");
    label(&mut s, v1, "-", "GND");
    let v2 = s.add(Kind::VSource, (12, 0), 0);
    s.components[v2].value = "PULSE(5 0 1m 1u 1u 8m 20m)".into();
    label(&mut s, v2, "+", "DTR");
    label(&mut s, v2, "-", "GND");
    let r1 = s.add(Kind::Resistor, (24, 0), 1);
    s.components[r1].value = "10k".into();
    label(&mut s, r1, "1", "VCC");
    label(&mut s, r1, "2", "RESET");
    let c1 = s.add(Kind::Capacitor, (34, 0), 1);
    s.components[c1].value = "100n".into();
    label(&mut s, c1, "1", "DTR");
    label(&mut s, c1, "2", "RESET");
    std::fs::write(root.join("reset_circuit.schjson"), serde_json::to_string_pretty(&s).unwrap()).unwrap();
}

/// Generates docs/examples/pullup_input.schjson: an input pin read through a pull-up. V1 = 5 V, R1 = 10k pull-up, R2 = the
/// button (100Meg = open, a few ohms = pressed; open it is also the pin's leakage), C2 = pin capacitance, C3 = a 2 pF
/// coupling from a noisy line V2 (5 V, 100 kHz): `cargo test -p app write_pullup_example -- --ignored`
#[test]
#[ignore]
fn write_pullup_example() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
    let mut s = sch_core::Schematic::default();
    let v1 = s.add(Kind::VSource, (0, 0), 0);
    s.components[v1].value = "5".into();
    label(&mut s, v1, "+", "VCC");
    label(&mut s, v1, "-", "GND");
    let v2 = s.add(Kind::VSource, (12, 0), 0);
    s.components[v2].value = "SIN(0 5 100k)".into();
    label(&mut s, v2, "+", "NOISE");
    label(&mut s, v2, "-", "GND");
    let r1 = s.add(Kind::Resistor, (24, 0), 1);
    s.components[r1].value = "10k".into();
    label(&mut s, r1, "1", "VCC");
    label(&mut s, r1, "2", "IN");
    let r2 = s.add(Kind::Resistor, (34, 0), 1);
    s.components[r2].value = "100Meg".into();
    label(&mut s, r2, "1", "IN");
    label(&mut s, r2, "2", "GND");
    let c2 = s.add(Kind::Capacitor, (44, 0), 1);
    s.components[c2].value = "5p".into();
    label(&mut s, c2, "1", "IN");
    label(&mut s, c2, "2", "GND");
    let c3 = s.add(Kind::Capacitor, (54, 0), 1);
    s.components[c3].value = "2p".into();
    label(&mut s, c3, "1", "NOISE");
    label(&mut s, c3, "2", "IN");
    std::fs::write(root.join("pullup_input.schjson"), serde_json::to_string_pretty(&s).unwrap()).unwrap();
}

/// Generates docs/examples/pin_led.schjson: an output pin (High = V1 5 V behind R2 = 25 ohm, the pin's output resistance)
/// driving a LED through R1: `cargo test -p app write_pin_led_example -- --ignored`
#[test]
#[ignore]
fn write_pin_led_example() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
    let mut s = sch_core::Schematic::default();
    let v1 = s.add(Kind::VSource, (0, 0), 0);
    s.components[v1].value = "5".into();
    label(&mut s, v1, "+", "HIGH");
    label(&mut s, v1, "-", "GND");
    // R1 = the series resistor (added first, so it gets the number 1), R2 = the pin's output resistance
    let r1 = s.add(Kind::Resistor, (22, 0), 1);
    s.components[r1].value = "330".into();
    label(&mut s, r1, "1", "PIN");
    label(&mut s, r1, "2", "LED");
    let r2 = s.add(Kind::Resistor, (12, 0), 1);
    s.components[r2].value = "25".into();
    label(&mut s, r2, "1", "HIGH");
    label(&mut s, r2, "2", "PIN");
    let d1 = s.add(Kind::Led, (32, 0), 1);
    label(&mut s, d1, "A", "LED");
    label(&mut s, d1, "K", "GND");
    std::fs::write(root.join("pin_led.schjson"), serde_json::to_string_pretty(&s).unwrap()).unwrap();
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
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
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
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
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

/// Generates docs/examples/level_shift.schjson: a 5 V logic signal (V3, 0 - 5 V, 10 kHz, behind 100 ohm) brought down to 3.3 V
/// two ways: a divider (R1 1k + R2 2k, net D33) and a BSS138 shifter (gate on 3.3 V, 10k pull-ups to 5 V on net H and to
/// 3.3 V on net L): `cargo test -p app write_level_shift_example -- --ignored`
#[test]
#[ignore]
fn write_level_shift_example() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
    let def = part_lib::EXAMPLES.iter().map(|(_, t)| serde_json::from_str::<part_lib::PartDef>(t).unwrap()).find(|d| d.name == "BSS138").unwrap();
    let mut s = sch_core::Schematic::default();
    // supplies and the 5 V side signal: V1 = 5 V, V2 = 3.3 V, V3 = the signal
    let v1 = s.add(Kind::VSource, (0, 0), 0);
    s.components[v1].value = "5".into();
    label(&mut s, v1, "+", "V5");
    label(&mut s, v1, "-", "GND");
    let v2 = s.add(Kind::VSource, (10, 0), 0);
    s.components[v2].value = "3.3".into();
    label(&mut s, v2, "+", "V33");
    label(&mut s, v2, "-", "GND");
    let v3 = s.add(Kind::VSource, (24, 0), 0);
    s.components[v3].value = "PULSE(0 5 10u 20n 20n 40u 100u)".into();
    label(&mut s, v3, "+", "SIG");
    label(&mut s, v3, "-", "GND");
    // the signal's output resistance, then the two ways down
    let rs = s.add(Kind::Resistor, (34, 0), 1);
    s.components[rs].value = "100".into();
    label(&mut s, rs, "1", "SIG");
    label(&mut s, rs, "2", "H");
    // divider: R1 from H to D33, R2 from D33 to GND
    let r1 = s.add(Kind::Resistor, (44, 0), 1);
    s.components[r1].value = "1k".into();
    label(&mut s, r1, "1", "H");
    label(&mut s, r1, "2", "D33");
    let r2 = s.add(Kind::Resistor, (54, 0), 1);
    s.components[r2].value = "2k".into();
    label(&mut s, r2, "1", "D33");
    label(&mut s, r2, "2", "GND");
    // BSS138 shifter (pins: 1 = G, 3 = D, 2 = S): drain on H (5 V side), source on L (3.3 V side), gate on 3.3 V; pull-ups on both sides
    let q = s.add_custom(def.symbol(), &def.default_value(), &def.footprint_name(), (66, 0), 0);
    label(&mut s, q, "1", "V33");
    label(&mut s, q, "3", "H");
    label(&mut s, q, "2", "L");
    let rh = s.add(Kind::Resistor, (78, 0), 1);
    s.components[rh].value = "10k".into();
    label(&mut s, rh, "1", "V5");
    label(&mut s, rh, "2", "H");
    let rl = s.add(Kind::Resistor, (88, 0), 1);
    s.components[rl].value = "10k".into();
    label(&mut s, rl, "1", "V33");
    label(&mut s, rl, "2", "L");
    std::fs::write(root.join("level_shift.schjson"), serde_json::to_string_pretty(&s).unwrap()).unwrap();
}

/// Generates docs/examples/uart_line.schjson: the serial frame of the letter 'A' (0x41, 9600 baud, 8N1) from a 5 V pin
/// (V1, PWL), 100 ohm output resistance (R1), a cable (R2 1k + C1 100p) down to the receiver's pin RX:
/// `cargo test -p app write_uart_example -- --ignored`
#[test]
#[ignore]
fn write_uart_example() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
    let mut s = sch_core::Schematic::default();
    // the frame: idle high, start bit (low), 8 data bits LSB first, stop bit (high)
    let bit_us = 1e6 / 9600.0;
    let t0 = 100.0;
    let mut levels = vec![0.0]; // start
    levels.extend((0..8).map(|i| if (0x41u32 >> i) & 1 == 1 { 5.0 } else { 0.0 }));
    levels.push(5.0); // stop
    let mut pwl = String::from("PWL(0 5");
    let mut prev = 5.0;
    for (k, lv) in levels.iter().enumerate() {
        let t = t0 + k as f64 * bit_us;
        if *lv != prev {
            pwl += &format!(" {:.3}u {prev} {:.3}u {lv}", t, t + 0.02);
            prev = *lv;
        }
    }
    pwl += ")";
    let v1 = s.add(Kind::VSource, (0, 0), 0);
    s.components[v1].value = pwl;
    label(&mut s, v1, "+", "TX");
    label(&mut s, v1, "-", "GND");
    let r1 = s.add(Kind::Resistor, (12, 0), 1);
    s.components[r1].value = "100".into();
    label(&mut s, r1, "1", "TX");
    label(&mut s, r1, "2", "LINE");
    let r2 = s.add(Kind::Resistor, (22, 0), 1);
    s.components[r2].value = "1k".into();
    label(&mut s, r2, "1", "LINE");
    label(&mut s, r2, "2", "RX");
    let c1 = s.add(Kind::Capacitor, (32, 0), 1);
    s.components[c1].value = "100p".into();
    label(&mut s, c1, "1", "RX");
    label(&mut s, c1, "2", "GND");
    std::fs::write(root.join("uart_line.schjson"), serde_json::to_string_pretty(&s).unwrap()).unwrap();
}

/// Generates docs/examples/datasheet_diode.schjson: 5 V -> R1 100 ohm (R_2512, so the resistor stays inside its own rating) ->
/// a 1N4148 (data sheet: 100 V, 0.2 A, 0.5 W), for the
/// data sheet lesson ("部品選びのヒント" and the rating check): `cargo test -p app write_datasheet_example -- --ignored`
#[test]
#[ignore]
fn write_datasheet_example() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
    let def = part_lib::EXAMPLES.iter().map(|(_, t)| serde_json::from_str::<part_lib::PartDef>(t).unwrap()).find(|d| d.name == "1N4148").unwrap();
    let pin = |name: &str| def.pins.iter().find(|p| p.name == name).unwrap().number.clone();
    let mut s = sch_core::Schematic::default();
    let v1 = s.add(Kind::VSource, (0, 0), 0);
    s.components[v1].value = "5".into();
    label(&mut s, v1, "+", "VIN");
    label(&mut s, v1, "-", "GND");
    let r1 = s.add(Kind::Resistor, (12, 0), 1);
    s.components[r1].value = "100".into();
    s.components[r1].footprint = "R_2512".into();
    label(&mut s, r1, "1", "VIN");
    label(&mut s, r1, "2", "A");
    let d1 = s.add_custom(def.symbol(), &def.default_value(), &def.footprint_name(), (24, 0), 1);
    label(&mut s, d1, &pin("A"), "A");
    label(&mut s, d1, &pin("K"), "GND");
    std::fs::write(root.join("datasheet_diode.schjson"), serde_json::to_string_pretty(&s).unwrap()).unwrap();
}

/// Generates docs/examples/usb_vbus.schjson: the 5 V of a USB port (V1) behind the host's port switch (R1 0.5 ohm), a cable
/// (L1 0.5 uH, R2 0.25 ohm), the device end VBUS with the bulk capacitor C1 (10 uF) and the device's load R3 (50 ohm = 100 mA); the
/// resistors are R_2512 so that the default stays inside their power rating:
/// `cargo test -p app write_usb_vbus_example -- --ignored`
#[test]
#[ignore]
fn write_usb_vbus_example() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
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

/// Generates docs/examples/usb_speed.schjson: how a USB host tells the speed of a device. V1 = 3.3 V (the device's supply), R1 = the
/// 1.5k pull-up on D+ (a full-speed device; R2 = 100Meg on D- is "no pull-up"), R3 and R4 = the host's 15k pull-downs on D+ / D-:
/// `cargo test -p app write_usb_speed_example -- --ignored`
#[test]
#[ignore]
fn write_usb_speed_example() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
    let mut s = sch_core::Schematic::default();
    let v1 = s.add(Kind::VSource, (0, 0), 0);
    s.components[v1].value = "3.3".into();
    label(&mut s, v1, "+", "V33");
    label(&mut s, v1, "-", "GND");
    // the device: pull-ups (R1 on D+, R2 on D-)
    let r1 = s.add(Kind::Resistor, (14, 0), 1);
    s.components[r1].value = "1.5k".into();
    label(&mut s, r1, "1", "V33");
    label(&mut s, r1, "2", "DP");
    let r2 = s.add(Kind::Resistor, (26, 0), 1);
    s.components[r2].value = "100Meg".into();
    label(&mut s, r2, "1", "V33");
    label(&mut s, r2, "2", "DM");
    // the host: pull-downs (R3 on D+, R4 on D-)
    let r3 = s.add(Kind::Resistor, (38, 0), 1);
    s.components[r3].value = "15k".into();
    label(&mut s, r3, "1", "DP");
    label(&mut s, r3, "2", "GND");
    let r4 = s.add(Kind::Resistor, (50, 0), 1);
    s.components[r4].value = "15k".into();
    label(&mut s, r4, "1", "DM");
    label(&mut s, r4, "2", "GND");
    std::fs::write(root.join("usb_speed.schjson"), serde_json::to_string_pretty(&s).unwrap()).unwrap();
}

/// Generates docs/examples/usb_signal.schjson: a full-speed D+ driver (V1 0 - 3.3 V, 12 Mbit/s bits: 83 ns) behind R1 = 40 ohm,
/// a cable (C1 = 100 pF) and the ESD protection (C2 = 5 pF), seen at the receiver pin DP: `cargo test -p app write_usb_signal_example -- --ignored`
#[test]
#[ignore]
fn write_usb_signal_example() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
    let mut s = sch_core::Schematic::default();
    let v1 = s.add(Kind::VSource, (0, 0), 0);
    s.components[v1].value = "PULSE(0 3.3 20n 1n 1n 82n 166n)".into();
    label(&mut s, v1, "+", "DRV");
    label(&mut s, v1, "-", "GND");
    let r1 = s.add(Kind::Resistor, (12, 0), 1);
    s.components[r1].value = "40".into();
    label(&mut s, r1, "1", "DRV");
    label(&mut s, r1, "2", "DP");
    let c1 = s.add(Kind::Capacitor, (24, 0), 1);
    s.components[c1].value = "100p".into();
    label(&mut s, c1, "1", "DP");
    label(&mut s, c1, "2", "GND");
    let c2 = s.add(Kind::Capacitor, (34, 0), 1);
    s.components[c2].value = "5p".into();
    label(&mut s, c2, "1", "DP");
    label(&mut s, c2, "2", "GND");
    std::fs::write(root.join("usb_signal.schjson"), serde_json::to_string_pretty(&s).unwrap()).unwrap();
}

/// Generates docs/examples/pwm_filter.schjson: an Arduino PWM pin (V1: 0 / 5 V, 490 Hz, 50 % duty) through an RC low-pass filter
/// (R1 10k, C1 1 uF) to an analog output OUT with the load R2 (1 Meg): `cargo test -p app write_pwm_example -- --ignored`
#[test]
#[ignore]
fn write_pwm_example() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
    let mut s = sch_core::Schematic::default();
    let v1 = s.add(Kind::VSource, (0, 0), 0);
    s.components[v1].value = "PULSE(0 5 0 20n 20n 1.02m 2.04m)".into();
    label(&mut s, v1, "+", "PWM");
    label(&mut s, v1, "-", "GND");
    let r1 = s.add(Kind::Resistor, (12, 0), 1);
    s.components[r1].value = "10k".into();
    label(&mut s, r1, "1", "PWM");
    label(&mut s, r1, "2", "OUT");
    let c1 = s.add(Kind::Capacitor, (24, 0), 1);
    s.components[c1].value = "1u".into();
    label(&mut s, c1, "1", "OUT");
    label(&mut s, c1, "2", "GND");
    let r2 = s.add(Kind::Resistor, (36, 0), 1);
    s.components[r2].value = "1Meg".into();
    label(&mut s, r2, "1", "OUT");
    label(&mut s, r2, "2", "GND");
    std::fs::write(root.join("pwm_filter.schjson"), serde_json::to_string_pretty(&s).unwrap()).unwrap();
}

/// Generates docs/examples/ldo_compare.schjson: two 3.3 V low-dropout regulators on one input (V1 = 5 V): U1 = AMS1117-3.3 (dropout
/// 1.1 V, up to 15 V in), U2 = MCP1700-3302 (dropout 0.2 V, up to 6 V in), each with a 33 ohm load (100 mA) and its capacitors:
/// `cargo test -p app write_ldo_example -- --ignored`
#[test]
#[ignore]
fn write_ldo_example() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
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
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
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

/// Generates docs/examples/chatter_kickback.schjson: a 12 V solenoid (L1 100 mH + R1 100 ohm winding) switched by a contact SW1 that
/// closes at 1 ms and opens at 6 ms, bouncing 4 times within 1 ms each time (`Component::contact`, a relay's contact drawn as a push
/// button). Its state is read by a 5 V 74HC04 (U1) through a 15 k / 10 k divider (12 V → 4.8 V on IN). No flyback diode: each time
/// the contact opens, the coil drives COIL to about −3 kV (its current into the 25 k of the divider) and IN to about −1.2 kV, far below
/// U1's GND − 0.5 V; the learner adds a 1N4007 across the coil (cathode on COIL). The sheet opens with 10 ms of transient:
/// `cargo test -p app write_chatter_kickback_example -- --ignored`
#[test]
#[ignore]
fn write_chatter_kickback_example() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
    let find = |n: &str| {
        let (_, t) = part_lib::EXAMPLES.iter().find(|(k, _)| *k == n).unwrap_or_else(|| panic!("{n}"));
        serde_json::from_str::<part_lib::PartDef>(t).unwrap()
    };
    let mut s = sch_core::Schematic::default();
    let v1 = s.add(Kind::VSource, (0, 0), 0);
    s.components[v1].value = "12".into();
    label(&mut s, v1, "+", "V12");
    label(&mut s, v1, "-", "GND");
    let sw = find("SW_PUSH");
    let sw1 = s.add_custom(sw.symbol(), &sw.default_value(), &sw.footprint_name(), (14, 0), 0);
    s.components[sw1].contact = Some(sch_core::contact::ContactMotion { at: 1e-3, release: 6e-3, bounces: 4, span: 1e-3 });
    label(&mut s, sw1, "1", "V12");
    label(&mut s, sw1, "2", "COIL");
    let l1 = s.add(Kind::Inductor, (30, 0), 1);
    s.components[l1].value = "100m".into();
    label(&mut s, l1, "1", "COIL");
    label(&mut s, l1, "2", "WIND");
    let r1 = s.add(Kind::Resistor, (42, 0), 1);
    s.components[r1].value = "100".into();
    s.components[r1].footprint = "R_2512".into();
    label(&mut s, r1, "1", "WIND");
    label(&mut s, r1, "2", "GND");
    let r2 = s.add(Kind::Resistor, (54, 0), 1);
    s.components[r2].value = "15k".into();
    label(&mut s, r2, "1", "COIL");
    label(&mut s, r2, "2", "IN");
    let r3 = s.add(Kind::Resistor, (66, 0), 1);
    s.components[r3].value = "10k".into();
    label(&mut s, r3, "1", "IN");
    label(&mut s, r3, "2", "GND");
    let v2 = s.add(Kind::VSource, (78, 0), 0);
    s.components[v2].value = "5".into();
    label(&mut s, v2, "+", "VCC");
    label(&mut s, v2, "-", "GND");
    let ic = find("74HC04_DIP-14");
    let pin = |name: &str| ic.pins.iter().find(|p| p.name == name).unwrap().number.clone();
    let u1 = s.add_custom(ic.symbol(), &ic.default_value(), &ic.footprint_name(), (100, 0), 0);
    label(&mut s, u1, &pin("1A"), "IN");
    label(&mut s, u1, &pin("1Y"), "OUT");
    label(&mut s, u1, &pin("VCC"), "VCC");
    label(&mut s, u1, &pin("GND"), "GND");
    let mut v = serde_json::to_value(&s).unwrap();
    let settings = crate::schematic::SheetSettings { tran_stop: "10m".into(), tran_step: "1u".into(), ..Default::default() };
    crate::schematic::with_settings(&mut v, &settings);
    std::fs::write(root.join("chatter_kickback.schjson"), serde_json::to_string_pretty(&v).unwrap()).unwrap();
}

/// Generates docs/examples/flyback_coil.schjson: a relay coil (L1 100 mH + R1 100 ohm) switched on the low side by a 2N7000 (Q1) from
/// 12 V (V1); the gate is driven by a 5 V pin (V2, on at 1 ms for 3 ms). No flyback diode yet: the learner adds one (anode on DRAIN,
/// cathode on VCC): `cargo test -p app write_flyback_example -- --ignored`
#[test]
#[ignore]
fn write_flyback_example() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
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

/// Generates docs/examples/button_bounce.schjson: a button that bounces. V1 is what the contact does (PWL: open = 5 V, closes at 1 ms,
/// bounces back and forth until 2.1 ms), R1 = 10k stands for the pull-up, C1 = the debounce capacitor on the input pin IN (1 nF = hardly any):
/// `cargo test -p app write_bounce_example -- --ignored`
#[test]
#[ignore]
fn write_bounce_example() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
    let mut s = sch_core::Schematic::default();
    let v1 = s.add(Kind::VSource, (0, 0), 0);
    s.components[v1].value = "PWL(0 5 1m 5 1.001m 0 1.1m 0 1.101m 5 1.25m 5 1.251m 0 1.4m 0 1.401m 5 1.6m 5 1.601m 0 1.8m 0 1.801m 5 2.1m 5 2.101m 0 6m 0)".into();
    label(&mut s, v1, "+", "CONTACT");
    label(&mut s, v1, "-", "GND");
    let r1 = s.add(Kind::Resistor, (14, 0), 1);
    s.components[r1].value = "10k".into();
    label(&mut s, r1, "1", "CONTACT");
    label(&mut s, r1, "2", "IN");
    let c1 = s.add(Kind::Capacitor, (28, 0), 1);
    s.components[c1].value = "1n".into();
    label(&mut s, c1, "1", "IN");
    label(&mut s, c1, "2", "GND");
    std::fs::write(root.join("button_bounce.schjson"), serde_json::to_string_pretty(&s).unwrap()).unwrap();
}

/// Generates docs/examples/coin_cell_led.schjson (CR2032 -> resistor -> LED):
/// `cargo test -p app write_coin_cell_example -- --ignored`
#[test]
#[ignore]
fn write_coin_cell_example() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
    let def = part_lib::EXAMPLES.iter().map(|(_, t)| serde_json::from_str::<part_lib::PartDef>(t).unwrap()).find(|d| d.name == "CR2032").unwrap();
    let mut s = sch_core::Schematic::default();
    let bt = s.add_custom(def.symbol(), &def.default_value(), &def.footprint_name(), (0, 0), 0);
    let r = s.add(Kind::Resistor, (20, 0), 0);
    s.components[r].value = "100".into();
    let d = s.add(Kind::Led, (34, 0), 0);
    let label = |s: &mut sch_core::Schematic, idx: usize, pin: &str, text: &str| {
        let (_, pt) = s.components[idx].pins().into_iter().find(|(n, _)| n == pin).unwrap();
        let c = s.components[idx].pos;
        let (dx, dy) = (pt.0 - c.0, pt.1 - c.1);
        let end = if dx.abs() >= dy.abs() { (pt.0 + 3 * dx.signum(), pt.1) } else { (pt.0, pt.1 + 3 * dy.signum()) };
        s.wires.push(Wire { a: pt, b: end });
        s.labels.push(sch_core::Label { pos: end, text: text.into() });
    };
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
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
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
    let label = |s: &mut sch_core::Schematic, idx: usize, pin: usize, text: &str| {
        let pt = s.components[idx].pins()[pin].1;
        let c = s.components[idx].pos;
        let (dx, dy) = (pt.0 - c.0, pt.1 - c.1);
        let end = if dx.abs() >= dy.abs() { (pt.0 + 3 * dx.signum(), pt.1) } else { (pt.0, pt.1 + 3 * dy.signum()) };
        s.wires.push(Wire { a: pt, b: end });
        s.labels.push(sch_core::Label { pos: end, text: text.into() });
    };
    for (i, p) in s.components[t].pins().iter().enumerate() { println!("T pin {i} {:?} {:?}", p.0, p.1); }
    for (i, p) in s.components[diodes[0]].pins().iter().enumerate() { println!("D pin {i} {:?} {:?}", p.0, p.1); }
    label(&mut s, v, 0, "MAINS");
    label(&mut s, v, 1, "GND");
    label(&mut s, t, 0, "MAINS");
    label(&mut s, t, 1, "GND");
    label(&mut s, t, 2, "AC1");
    label(&mut s, t, 3, "AC2");
    // pins of a diode: 0 = anode, 1 = cathode
    for (k, (a, kk)) in [("AC1", "VDC"), ("AC2", "VDC"), ("GND", "AC1"), ("GND", "AC2")].iter().enumerate() {
        label(&mut s, diodes[k], 0, a);
        label(&mut s, diodes[k], 1, kk);
    }
    label(&mut s, c, 0, "VDC");
    label(&mut s, c, 1, "GND");
    label(&mut s, r, 0, "VDC");
    label(&mut s, r, 1, "GND");
    std::fs::write(root.join("bridge_rectifier.schjson"), serde_json::to_string_pretty(&s).unwrap()).unwrap();
}

/// Generates docs/examples/variable_supply.schjson (100 V AC -> transformer -> bridge -> smoothing -> LM317 whose
/// R2 is the output dial, 100 ohm load): `cargo test -p app write_variable_supply_example -- --ignored`
#[test]
#[ignore]
fn write_variable_supply_example() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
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
    let label = |s: &mut sch_core::Schematic, idx: usize, pin: usize, text: &str| {
        let pt = s.components[idx].pins()[pin].1;
        let c = s.components[idx].pos;
        let (dx, dy) = (pt.0 - c.0, pt.1 - c.1);
        let end = if dx.abs() >= dy.abs() { (pt.0 + 3 * dx.signum(), pt.1) } else { (pt.0, pt.1 + 3 * dy.signum()) };
        s.wires.push(Wire { a: pt, b: end });
        s.labels.push(sch_core::Label { pos: end, text: text.into() });
    };
    label(&mut s, v, 0, "MAINS");
    label(&mut s, v, 1, "GND");
    label(&mut s, t, 0, "MAINS");
    label(&mut s, t, 1, "GND");
    label(&mut s, t, 2, "AC1");
    label(&mut s, t, 3, "AC2");
    // pins of a diode: 0 = anode, 1 = cathode
    for (k, (a, kk)) in [("AC1", "VDC"), ("AC2", "VDC"), ("GND", "AC1"), ("GND", "AC2")].iter().enumerate() {
        label(&mut s, diodes[k], 0, a);
        label(&mut s, diodes[k], 1, kk);
    }
    label(&mut s, c1, 0, "VDC");
    label(&mut s, c1, 1, "GND");
    label_pin(&mut s, u1, "3", "VDC");
    label_pin(&mut s, u1, "2", "VOUT");
    label_pin(&mut s, u1, "1", "ADJ");
    label(&mut s, r1, 0, "VOUT");
    label(&mut s, r1, 1, "ADJ");
    label(&mut s, r2, 0, "ADJ");
    label(&mut s, r2, 1, "GND");
    label(&mut s, c2, 0, "VOUT");
    label(&mut s, c2, 1, "GND");
    label(&mut s, r3, 0, "VOUT");
    label(&mut s, r3, 1, "GND");
    std::fs::write(root.join("variable_supply.schjson"), serde_json::to_string_pretty(&s).unwrap()).unwrap();
}

/// Generates docs/examples/mosfet_switch.schjson (5 V pulse -> 2N7000 gate -> 47 ohm load to 5 V):
/// `cargo test -p app write_mosfet_example -- --ignored`
#[test]
#[ignore]
fn write_mosfet_example() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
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
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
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
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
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
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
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
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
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
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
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
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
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

/// Generates docs/examples/series_regulator.schjson (TL431 2.5 V reference + LM358 + NPN pass transistor
/// and feedback divider -> 5 V, 100 ohm load):
/// `cargo test -p app write_series_regulator_example -- --ignored`
#[test]
#[ignore]
fn write_series_regulator_example() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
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
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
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
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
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
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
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
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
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

/// Generates docs/examples/regulator_led.schjson (12 V -> LM7805 -> resistor -> LED):
/// `cargo test -p app write_library_demo -- --ignored`
#[test]
#[ignore]
fn write_library_demo() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
    let def = part_lib::EXAMPLES
        .iter()
        .map(|(_, t)| serde_json::from_str::<part_lib::PartDef>(t).unwrap())
        .find(|d| d.name == "LM7805")
        .unwrap();
    let mut sch = sch_core::Schematic::default();
    sch.add(Kind::VSource, (0, 0), 0);
    sch.components[0].value = "12".into();
    sch.add_custom(def.symbol(), &def.default_value(), &def.footprint_name(), (14, 0), 0);
    sch.add(Kind::Resistor, (22, 0), 0);
    sch.components[2].value = "330".into();
    sch.add(Kind::Led, (28, 0), 0);
    sch.add(Kind::Ground, (0, 8), 0);
    for (a, b) in [
        ((0, -2), (0, -6)), ((0, -6), (10, -6)), ((10, -6), (10, 0)), // V1+ -> IN
        ((18, 0), (20, 0)), ((24, 0), (26, 0)),                       // OUT -> R1 -> LED
        ((30, 0), (30, 8)), ((14, 4), (14, 8)), ((0, 2), (0, 8)), ((0, 8), (30, 8)),
    ] {
        sch.wires.push(Wire { a, b });
    }
    std::fs::write(root.join("regulator_led.schjson"), serde_json::to_string_pretty(&sch).unwrap()).unwrap();
}

/// Scratch board with one of every bundled footprint (not part of the repository):
/// `cargo test -p app write_footprint_sheet -- --ignored`
#[test]
#[ignore]
fn write_footprint_sheet() {
    let mut b = pcb_core::Board::new("sheet", 90.0, 50.0);
    let mut seen = std::collections::HashSet::new();
    let (mut x, mut y, mut n) = (8.0, 42.0, 0);
    for (_, text) in part_lib::EXAMPLES {
        let def: part_lib::PartDef = serde_json::from_str(text).unwrap();
        if !seen.insert(def.footprint_name()) {
            continue;
        }
        b.add_footprint(def.footprint().unwrap());
        n += 1;
        let refdes = format!("U{n}");
        b.set_part(pcb_core::Part { refdes, value: def.name.clone(), footprint: def.footprint_name(), pos: Point::new(x, y), rot: 0, side: Side::Top }).unwrap();
        x += if def.footprint_name().contains("TQFP") { 16.0 } else { 11.0 };
        if x > 80.0 {
            x = 8.0;
            y -= 14.0;
        }
    }
    let dir = std::env::temp_dir().join("claude");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("sheet.pcbjson"), serde_json::to_string_pretty(&b).unwrap()).unwrap();
}

/// Generates docs/examples/three_phase_wye.schjson (3-phase source -> three 100 ohm loads, wye) and
/// docs/examples/three_phase_rectifier.schjson (3-phase source -> 6-diode bridge -> 470 uF + 100 ohm):
/// `cargo test -p app write_three_phase_examples -- --ignored`
#[test]
#[ignore]
fn write_three_phase_examples() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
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

/// Generates docs/examples/uln2803a_model.schjson: the same relay-coil load (120 ohm from 12 V) switched by the library ULN2803A (U1, the
/// packaged equivalent model, a reference) and by a hand-built equivalent of one channel: R3 2.7k input, R4 7.2k and R5 3k turn-off resistors,
/// two 2N3904 as a Darlington (Q1, Q2), the clamp diode D1 and R6 = 0.01 ohm in Q2's emitter (the learner raises it to about 1.5 ohm). Both are
/// driven from the same 5 V (V2). `cargo test -p app write_uln2803a_example -- --ignored`
#[test]
#[ignore]
fn write_uln2803a_example() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
    let part = |name: &str| part_lib::EXAMPLES.iter().map(|(_, t)| serde_json::from_str::<part_lib::PartDef>(t).unwrap()).find(|d| d.name == name).unwrap();
    let (uln, npn) = (part("ULN2803A"), part("2N3904"));
    let pin = |def: &part_lib::PartDef, name: &str| def.pins.iter().find(|p| p.name == name).unwrap_or_else(|| panic!("pin {name}")).number.clone();
    let mut s = sch_core::Schematic::default();
    // a short wire out of the pin on the side of the symbol the pin belongs to (a tall symbol: the offset alone would point sideways pins up)
    let label = |s: &mut sch_core::Schematic, idx: usize, pin: &str, text: &str| {
        let (_, pt) = s.components[idx].pins().into_iter().find(|(n, _)| n == pin).unwrap_or_else(|| panic!("pin {pin}"));
        let side = s.components[idx].custom.as_ref().and_then(|c| c.pins.iter().find(|p| p.number == pin)).map(|p| p.side);
        let end = match side {
            Some(sch_core::PinSide::Left) => (pt.0 - 3, pt.1),
            Some(sch_core::PinSide::Right) => (pt.0 + 3, pt.1),
            Some(sch_core::PinSide::Top) => (pt.0, pt.1 - 3),
            Some(sch_core::PinSide::Bottom) => (pt.0, pt.1 + 3),
            None => {
                let c = s.components[idx].pos;
                let (dx, dy) = (pt.0 - c.0, pt.1 - c.1);
                if dx.abs() >= dy.abs() { (pt.0 + 3 * dx.signum(), pt.1) } else { (pt.0, pt.1 + 3 * dy.signum()) }
            }
        };
        s.wires.push(Wire { a: pt, b: end });
        s.labels.push(sch_core::Label { pos: end, text: text.into() });
    };
    // sources: 12 V supply (also the relay supply), 5 V from a microcontroller pin
    let v1 = s.add(Kind::VSource, (0, 0), 0);
    s.components[v1].value = "12".into();
    label(&mut s, v1, "+", "VCC");
    label(&mut s, v1, "-", "GND");
    let v2 = s.add(Kind::VSource, (12, 0), 0);
    s.components[v2].value = "5".into();
    label(&mut s, v2, "+", "IN");
    label(&mut s, v2, "-", "GND");
    // the packaged part (reference): IN1 -> OUT1, unused inputs on GND, unused outputs named
    let u1 = s.add_custom(uln.symbol(), &uln.default_value(), &uln.footprint_name(), (36, 14), 0);
    label(&mut s, u1, &pin(&uln, "IN1"), "IN");
    for i in 2..=8 {
        label(&mut s, u1, &pin(&uln, &format!("IN{i}")), "GND");
        label(&mut s, u1, &pin(&uln, &format!("OUT{i}")), &format!("NC{i}"));
    }
    label(&mut s, u1, &pin(&uln, "GND"), "GND");
    label(&mut s, u1, &pin(&uln, "COM"), "VCC");
    label(&mut s, u1, &pin(&uln, "OUT1"), "OUTA");
    let r1 = s.add(Kind::Resistor, (70, 0), 1);
    s.components[r1].value = "120".into();
    // a relay coil is not a chip resistor: a name the rating check does not know, so that the coil's 1 W is not "over the limit"
    s.components[r1].footprint = "Relay_coil".into();
    label(&mut s, r1, "1", "VCC");
    label(&mut s, r1, "2", "OUTA");
    // the hand-built channel
    let two = |s: &mut sch_core::Schematic, x: i32, value: &str, a: &str, b: &str| {
        let r = s.add(Kind::Resistor, (x, 54), 1);
        s.components[r].value = value.into();
        label(s, r, "1", a);
        label(s, r, "2", b);
        r
    };
    let r2 = two(&mut s, 98, "120", "VCC", "OUTB");
    s.components[r2].footprint = "Relay_coil".into();
    two(&mut s, 0, "2.7k", "IN", "B1");
    two(&mut s, 12, "7.2k", "B1", "GND");
    two(&mut s, 50, "3k", "E1", "GND");
    // 1.5 ohm at 320 mA is 0.15 W: a 1206 (0.25 W), not the default 0805 (0.125 W)
    let r6 = two(&mut s, 80, "0.01", "QE", "GND");
    s.components[r6].footprint = "R_1206".into();
    let q1 = s.add_custom(npn.symbol(), &npn.default_value(), &npn.footprint_name(), (30, 56), 0);
    label(&mut s, q1, &pin(&npn, "B"), "B1");
    label(&mut s, q1, &pin(&npn, "C"), "OUTB");
    label(&mut s, q1, &pin(&npn, "E"), "E1");
    let q2 = s.add_custom(npn.symbol(), &npn.default_value(), &npn.footprint_name(), (62, 56), 0);
    label(&mut s, q2, &pin(&npn, "B"), "E1");
    label(&mut s, q2, &pin(&npn, "C"), "OUTB");
    label(&mut s, q2, &pin(&npn, "E"), "QE");
    let d1 = s.add(Kind::Diode, (110, 54), 1);
    s.components[d1].value = "1N4007".into();
    label(&mut s, d1, "A", "OUTB");
    label(&mut s, d1, "K", "VCC");
    std::fs::write(root.join("uln2803a_model.schjson"), serde_json::to_string_pretty(&s).unwrap()).unwrap();
}

/// Writes docs/examples/two_sheets.schjson (the regulator_led circuit split over two sheets, joined by the net label 5V):
/// `cargo test -p app write_two_sheets_example -- --ignored`
#[test]
#[ignore]
fn write_two_sheets_example() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
    let src: sch_core::Schematic = serde_json::from_str(&std::fs::read_to_string(root.join("regulator_led.schjson")).unwrap()).unwrap();
    let part = |r: &str| src.components.iter().find(|c| c.refdes == r).unwrap().clone();
    let mut s = sch_core::Schematic::default();
    // sheet 1: the supply (12 V -> LM7805), its output named 5V
    s.components = vec![part("V1"), part("U1"), part("#PWR01")];
    for (a, b) in [((0, -2), (0, -6)), ((0, -6), (10, -6)), ((10, -6), (10, 0)), ((14, 4), (14, 8)), ((0, 2), (0, 8)), ((0, 8), (14, 8)), ((18, 0), (22, 0))] {
        s.wires.push(Wire { a, b });
    }
    s.labels.push(sch_core::Label { pos: (22, 0), text: "5V".into() });
    s.add_sheet();
    // sheet 2: the load, taking 5V by the same label
    s.components = vec![part("R1"), part("D1")];
    let gnd = s.add(Kind::Ground, (30, 8), 0);
    s.components[gnd].refdes = "#PWR02".into();
    for (a, b) in [((24, 0), (26, 0)), ((30, 0), (30, 8))] {
        s.wires.push(Wire { a, b });
    }
    s.labels.push(sch_core::Label { pos: (20, 0), text: "5V".into() });
    s.rename_sheet(0, "電源");
    s.rename_sheet(1, "負荷");
    s.switch_sheet(0);
    std::fs::write(root.join("two_sheets.schjson"), serde_json::to_string_pretty(&s).unwrap()).unwrap();
}

/// Generates docs/examples/work_in_progress/diff_lanes_routed.pcbjson for the board lesson on pairs of differential pairs:
/// two headers 52 mm apart carry two lanes (LANE0, LANE1) as pairs, routed side by side on the top layer; lane 0 has a
/// serpentine already (bent together, as `match_pairs` does it: it had to go round something), lane 1 is straight and so shorter.
/// `cargo test -p app write_diff_lanes_board -- --ignored --nocapture` (after `docs/examples/diff_lanes.schjson` exists)
#[test]
#[ignore]
fn write_diff_lanes_board() {
    use pcb_core::autoroute::{route_pair, RouteOptions};
    use pcb_core::diffpair::{match_pairs, pair_report, DiffPair};
    use pcb_core::meander::MeanderOptions;
    use pcb_core::Zone;
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
    let mut app = App::default();
    app.sch.load_path(root.join("diff_lanes.schjson"));
    app.board_ed.import_from_schematic(&app.sch);
    let b = &mut app.board_ed.board;
    b.name = "diff_lanes".into();
    b.set_rect_outline(0.0, 0.0, 70.0, 24.0);
    b.place_part("J1", Point::new(8.0, 18.0), 0);
    b.place_part("J2", Point::new(60.0, 18.0), 0);
    b.place_part("C1", Point::new(66.0, 6.0), 0);
    let mut pairs = vec![DiffPair::new("LANE0", "LANE0_P", "LANE0_N"), DiffPair::new("LANE1", "LANE1_P", "LANE1_N")];
    for p in &mut pairs {
        p.gap = 0.3;
        // a slow signal: the router leaves the lines of a pair about 1.8 mm apart in length, which is within what is asked here
        p.max_skew = 2.0;
    }
    b.diff_pairs = pairs.clone();
    let opt = RouteOptions { track_width: 0.25, grid: 0.1, only_layers: Some(vec![Side::Top]), no_vias: true, ..RouteOptions::default() };
    for p in &pairs {
        let r = route_pair(b, p, &opt);
        println!("{}: routed {} failed {:?}", p.name, r.routed, r.failed);
    }
    b.zones.push(Zone::new("GND", Side::Bottom, vec![Point::new(1.0, 1.0), Point::new(69.0, 1.0), Point::new(69.0, 23.0), Point::new(1.0, 23.0)]));
    // the supply (3.3 V to the capacitor): the rest of the board, routed after the lanes
    let rest = pcb_core::autoroute::autoroute(b, &RouteOptions { track_width: 0.25, grid: 0.1, ..RouteOptions::default() }, Some("V3V3"));
    println!("V3V3: routed {} failed {:?}", rest.routed, rest.failed);
    let gnd = pcb_core::autoroute::autoroute(b, &RouteOptions { track_width: 0.25, grid: 0.1, ..RouteOptions::default() }, Some("GND"));
    println!("GND: routed {} failed {:?}", gnd.routed, gnd.failed);
    let before: Vec<_> = pairs.iter().map(|p| pair_report(b, p)).collect();
    println!("before: {before:?}");
    let target = before[0].len_p.max(before[0].len_n) + 12.0;
    let r = match_pairs(b, &pairs[..1], Some(target), &MeanderOptions::default());
    println!("lane 0 lengthened: {r:?}");
    for p in &pairs {
        println!("{}: {:?}", p.name, pair_report(b, p));
    }
    println!("DRC: {:?}", pcb_core::drc::check(b));
    println!("open: {}", pcb_core::ratsnest::ratsnest(b).len());
    std::fs::create_dir_all(root.join("work_in_progress")).unwrap();
    std::fs::write(root.join("work_in_progress/diff_lanes_routed.pcbjson"), serde_json::to_string_pretty(&*b).unwrap()).unwrap();
}

/// The two boards of the multi-board sample: a main board with the I2C pull-ups (R1, R2 4.7k to +5V) and a 4-pin header J1 (+5V, GND,
/// SDA, SCL), and a sensor board with the same header and its decoupling capacitor C1. Both headers are named the same, pin for pin.
fn multiboard_designs() -> Vec<(String, crate::project::Design)> {
    // the header's labels to the right of each pin (the `label` helper would run the lower pins' wires down through the next pin)
    let header = |s: &mut sch_core::Schematic| {
        let j = s.add(Kind::Header(4), (0, 0), 0);
        for (pin, net) in [("1", "+5V"), ("2", "GND"), ("3", "SDA"), ("4", "SCL")] {
            let (_, pt) = s.components[j].pins().into_iter().find(|(n, _)| n == pin).unwrap();
            let end = (pt.0 + 3, pt.1);
            s.wires.push(Wire { a: pt, b: end });
            s.labels.push(sch_core::Label { pos: end, text: net.into() });
        }
    };
    let mut main = sch_core::Schematic::default();
    header(&mut main);
    // the supply of the system (a USB port, say): 5 V on the main board, for the simulation only
    let v = main.add(Kind::VSource, (20, 40), 0);
    main.components[v].value = "5".into();
    main.components[v].sim_only = true;
    label(&mut main, v, "+", "+5V");
    label(&mut main, v, "-", "GND");
    for (k, net) in ["SDA", "SCL"].into_iter().enumerate() {
        let r = main.add(Kind::Resistor, (40, 15 * k as i32), 1);
        main.components[r].value = "4.7k".into();
        main.components[r].footprint = "R_0805".into();
        label(&mut main, r, "1", "+5V");
        label(&mut main, r, "2", net);
    }
    // the I2C controller's clock, for the simulation only: 100 kHz pulling SCL low through a diode (an open-drain output only pulls
    // down; the pull-up R2 lifts the line again, as slowly as the bus capacitance on the sensor board lets it)
    let clk = main.add(Kind::VSource, (70, 40), 0);
    main.components[clk].value = "PULSE(5 0 2u 10n 10n 5u 10u)".into();
    main.components[clk].sim_only = true;
    label(&mut main, clk, "+", "SCLK");
    label(&mut main, clk, "-", "GND");
    let d = main.add(Kind::Diode, (70, 10), 1);
    main.components[d].value = "1N4148".into();
    main.components[d].sim_only = true;
    label(&mut main, d, "A", "SCL");
    label(&mut main, d, "K", "SCLK");
    let mut sensor = sch_core::Schematic::default();
    header(&mut sensor);
    let c = sensor.add(Kind::Capacitor, (40, 0), 1);
    sensor.components[c].value = "100n".into();
    sensor.components[c].footprint = "C_0805".into();
    label(&mut sensor, c, "1", "+5V");
    label(&mut sensor, c, "2", "GND");
    // what the sensor draws, as a 1 kΩ load (5 mA at 5 V)
    let r = sensor.add(Kind::Resistor, (40, 15), 1);
    sensor.components[r].value = "1k".into();
    sensor.components[r].footprint = "R_0805".into();
    label(&mut sensor, r, "1", "+5V");
    label(&mut sensor, r, "2", "GND");
    // the capacitance of the cable and the sensor's input on SCL, for the simulation only (200 pF: τ = 4.7 kΩ × 200 pF ≈ 0.94 µs)
    let cb = sensor.add(Kind::Capacitor, (60, 0), 1);
    sensor.components[cb].value = "200p".into();
    sensor.components[cb].sim_only = true;
    label(&mut sensor, cb, "1", "SCL");
    label(&mut sensor, cb, "2", "GND");
    // each board: the parts taken from its schematic and placed by hand (the headers at the left edge)
    let design = |s: sch_core::Schematic, n: &str, size: (f64, f64), places: &[(&str, f64, f64)]| {
        let mut app = App::default();
        app.sch.adopt(s.clone(), None);
        app.board_ed.import_from_schematic(&app.sch);
        let b = &mut app.board_ed.board;
        b.name = n.into();
        b.set_rect_outline(0.0, 0.0, size.0, size.1);
        for (r, x, y) in places {
            b.place_part(r, Point::new(*x, *y), 0);
        }
        crate::project::Design { schematic: s, board: b.clone(), specs: vec![], bench: Default::default(), settings: Default::default() }
    };
    vec![
        ("main".into(), design(main, "main", (40.0, 30.0), &[("J1", 6.0, 22.0), ("R1", 25.0, 20.0), ("R2", 25.0, 10.0)])),
        ("sensor".into(), design(sensor, "sensor", (20.0, 15.0), &[("J1", 4.0, 12.0), ("C1", 13.0, 7.0), ("R1", 13.0, 11.0)])),
    ]
}

fn multiboard_link() -> sch_core::system::BoardLink {
    use sch_core::system::{BoardLink, LinkEnd};
    BoardLink { a: LinkEnd { design: "main".into(), refdes: "J1".into() }, b: LinkEnd { design: "sensor".into(), refdes: "J1".into() }, pairs: vec![], aliases: vec![], cable: None, colors: vec![] }
}

/// Generates docs/examples/multiboard_i2c.ccproj, the multi-board sample (two boards and the link of their headers; three sensor boards
/// are built): `cargo test -p app write_multiboard_example -- --ignored`
#[test]
#[ignore]
fn write_multiboard_example() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
    let mut d = multiboard_designs();
    let (_, main) = d.remove(0);
    let (_, sensor) = d.remove(0);
    // the sensor board stacked on the main board by the two headers (the height of the main board's header)
    let gap = pcb_core::stack::connector_height(&main.board, "J1").unwrap();
    let up = pcb_core::stack::mate(&main.board, "J1", &sensor.board, "J1", &[], gap, false).unwrap();
    assert!(up.worst < 1e-6, "{up:?}");
    let system = crate::project::System { names: vec!["main".into(), "sensor".into()], copies: vec![1, 3], active: 0, parked: vec![None, Some(sensor)], links: vec![multiboard_link()], places: vec![Some(Default::default()), Some(up.place)] };
    crate::project::save_system(&root.join("multiboard_i2c.ccproj"), &main, &system).unwrap();
}

/// Generates docs/examples/multiboard_cable.ccproj, the cable sample (E11): the boards of the multi-board sample laid side by side 30 mm
/// apart and joined by a cable from header to header (its length from `stack::beside`): `cargo test -p app write_multiboard_cable_example
/// -- --ignored`
#[test]
#[ignore]
fn write_multiboard_cable_example() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
    let mut d = multiboard_designs();
    let (_, main) = d.remove(0);
    let (_, sensor) = d.remove(0);
    let s = pcb_core::stack::beside(&main.board, "J1", &sensor.board, "J1", 30.0).unwrap();
    let mut link = multiboard_link();
    link.cable = Some(s.cable);
    let system = crate::project::System { names: vec!["main".into(), "sensor".into()], copies: vec![1, 1], active: 0, parked: vec![None, Some(sensor)], links: vec![link], places: vec![Some(Default::default()), Some(s.place)] };
    crate::project::save_system(&root.join("multiboard_cable.ccproj"), &main, &system).unwrap();
}

/// The cable sample checks clean and makes one 4-wire cable: red +5V, black GND, yellow SDA, green SCL, Dupont housings at both ends,
/// and the parts list carries its housings, contacts and wire.
#[test]
fn the_cable_sample_makes_its_harness() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
    let p = crate::project::load(&root.join("multiboard_cable.ccproj")).unwrap();
    let sensor = p.system.parked[1].as_ref().unwrap();
    let designs = [("main", &p.schematic), ("sensor", &sensor.schematic)];
    assert!(sch_core::system::check(&designs, &p.system.links).is_empty());
    let hs = sch_core::harness::harnesses(&designs, &p.system.links, &p.system.copies);
    assert_eq!(hs.len(), 1);
    let h = &hs[0];
    assert!(h.length_mm >= 50.0 && h.length_mm % 10.0 == 0.0, "{}", h.length_mm);
    let wires: Vec<(String, &str)> = h.wires.iter().map(|w| (w.signal(), w.color.as_str())).collect();
    assert_eq!(wires, [("+5V".to_string(), "red"), ("GND".into(), "black"), ("SDA".into(), "yellow"), ("SCL".into(), "green")]);
    assert!(h.mate_a.known && h.mate_b.known && h.mate_a.housing.contains("1×4"), "{:?}", h.mate_a);
    let bom = sch_core::harness::harness_bom(&hs);
    assert_eq!(bom.iter().find(|r| r.part == "コンタクト").map(|r| r.total), Some(8), "{bom:?}");
    // laid side by side: nothing runs into anything
    let places: Vec<pcb_core::stack::Place> = p.system.places.iter().map(|x| x.unwrap()).collect();
    assert!(pcb_core::stack::clashes(&[("main", &p.board, places[0]), ("sensor", &sensor.board, places[1])]).is_empty());
}

/// The multi-board sample opens with its two boards and link, the link checks clean (the same names pin for pin), and the whole parts
/// list counts the sensor board three times.
#[test]
fn the_multiboard_sample_checks_clean() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
    let p = crate::project::load(&root.join("multiboard_i2c.ccproj")).unwrap();
    assert_eq!(p.system.names, vec!["main".to_string(), "sensor".to_string()]);
    let sensor = p.system.parked[1].as_ref().unwrap();
    let designs = [("main", &p.schematic), ("sensor", &sensor.schematic)];
    let findings = sch_core::system::check(&designs, &p.system.links);
    assert!(findings.is_empty(), "{findings:?}");
    // every header pin on a net of its own (SDA and SCL apart): the check compares names, so the same slip on both boards would pass it
    for (_, s) in designs {
        let nets = sch_core::system::pin_nets(s);
        let mut names: Vec<&String> = (1..=4).filter_map(|k| nets.get(&("J1".to_string(), k.to_string()))).collect();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), 4, "{names:?}");
    }
    let rows = sch_core::system::system_bom(&designs, &p.system.copies);
    let header = rows.iter().find(|r| r.part.contains("ヘッダ")).unwrap();
    assert_eq!(header.total, 1 + 3, "one header on the main board, one on each of the three sensor boards");
    let r = rows.iter().find(|r| r.value == "4.7k").unwrap();
    assert_eq!(r.total, 2);
    assert!(rows.iter().all(|r| r.part != "電源"), "the supply is for the simulation only");
    // the whole system simulated: 5 V reaches the sensor board, and its 1 kΩ draws 5 mA through pin 1 of the headers
    let readings = sim_core::system::system_dc(&designs, &p.system.links).unwrap();
    let pin1 = readings.iter().find(|r| r.probe.pins.0 == "1").unwrap();
    assert!((pin1.v_b - 5.0).abs() < 1e-6 && (pin1.current.unwrap() - 5e-3).abs() < 1e-6, "{pin1:?}");
    // the whole system in time: the clock pulls SCL low (a diode drop), and the pull-up lifts it slowly through the sensor's 200 pF
    let t = sim_core::system::system_tran(&designs, &p.system.links, 20e-6).unwrap();
    let scl = t.pins.iter().find(|w| w.probe.pins.0 == "4").unwrap();
    let at = |x: f64| scl.v[t.time.iter().position(|&tt| tt >= x).unwrap()];
    assert!(at(6e-6) < 1.0, "low while the clock pulls: {}", at(6e-6));
    assert!((2.5..4.2).contains(&at(8e-6)), "1 µs into the rise, about 3.5 V: {}", at(8e-6));
    assert!(at(11.9e-6) > 4.8, "high again before the next pull: {}", at(11.9e-6));
    // stacked in 3D: the sensor board above the main board's header, nothing running into anything
    let places: Vec<pcb_core::stack::Place> = p.system.places.iter().map(|x| x.unwrap()).collect();
    let boards = [("main", &p.board, places[0]), ("sensor", &sensor.board, places[1])];
    assert!(pcb_core::stack::clashes(&boards).is_empty(), "{:?}", pcb_core::stack::clashes(&boards));
    assert!(places[1].offset[2] > 8.0, "above the header: {:?}", places[1]);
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
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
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
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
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
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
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
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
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

/// Generates docs/examples/buck_tps62933.schjson: the TI TPS62933 synchronous buck from 12 V to 5 V at 1 A (a current source as the
/// load), as the data sheet's design
/// example (6.8 uH, 44 uF, RFBT 52.5 k and RFBB 10 k, RT open = 500 kHz, CSS 6.8 nF = 1 ms of soft start, 0.1 uF from BST to
/// SW). EN and RT are left open (the part pulls EN up and runs at 500 kHz). The sheet opens with 1.5 ms of transient at a 40 ns
/// step (a fiftieth of a cycle): `cargo test -p app write_buck_tps62933_example -- --ignored`
#[test]
#[ignore]
fn write_buck_tps62933_example() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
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
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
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
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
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

/// Generates docs/examples/jfet_amp.schjson: the MMBF5457 JFET as a common-source amplifier with self bias (no divider:
/// the gate held at 0 V by 1 M, the source raised by its drain current through 680 ohm and bypassed by 100 uF), 4.7 k from
/// 12 V to the drain, 10 mV of 1 kHz in through 1 uF. 10 ms of transient at 10 us:
/// `cargo test -p app write_jfet_amp_example -- --ignored`
#[test]
#[ignore]
fn write_jfet_amp_example() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
    let (_, t) = part_lib::EXAMPLES.iter().find(|(k, _)| *k == "MMBF5457_SOT-23").unwrap();
    let q: part_lib::PartDef = serde_json::from_str(t).unwrap();
    let mut s = sch_core::Schematic::default();
    let two = |s: &mut sch_core::Schematic, kind: Kind, at: (i32, i32), value: &str, a: &str, b: &str| {
        let i = s.add(kind, at, 1);
        s.components[i].value = value.into();
        let (p1, p2) = if matches!(kind, Kind::VSource) { ("+", "-") } else { ("1", "2") };
        label(s, i, p1, a);
        label(s, i, p2, b);
    };
    two(&mut s, Kind::VSource, (0, 0), "12", "VDD", "GND");
    two(&mut s, Kind::VSource, (15, 15), "SIN(0 0.01 1k) AC 1", "SIG", "GND");
    two(&mut s, Kind::Capacitor, (30, 0), "1u", "SIG", "G");
    two(&mut s, Kind::Resistor, (40, 20), "1Meg", "G", "GND");
    let u = s.add_custom(q.symbol(), &q.default_value(), &q.footprint_name(), (55, 0), 0);
    for (pin, net) in [("1", "D"), ("2", "S"), ("3", "G")] {
        label(&mut s, u, pin, net);
    }
    two(&mut s, Kind::Resistor, (65, -20), "4.7k", "VDD", "D");
    two(&mut s, Kind::Resistor, (65, 20), "680", "S", "GND");
    two(&mut s, Kind::Capacitor, (75, 20), "100u", "S", "GND");
    two(&mut s, Kind::Capacitor, (85, -5), "1u", "D", "OUT");
    two(&mut s, Kind::Resistor, (95, 10), "100k", "OUT", "GND");
    let mut v = serde_json::to_value(&s).unwrap();
    let settings = crate::schematic::SheetSettings { tran_stop: "10m".into(), tran_step: "10u".into(), ..Default::default() };
    crate::schematic::with_settings(&mut v, &settings);
    std::fs::write(root.join("jfet_amp.schjson"), serde_json::to_string_pretty(&v).unwrap()).unwrap();
}

/// Generates docs/examples/charge_pump_icl7660.schjson: the ICL7660 making -5 V from +5 V as the data sheet's figure 11
/// draws it (C1 10 uF from CAP+ to CAP-, C2 10 uF from GND to VOUT), loaded with 470 ohm (about 10 mA), LV and OSC open.
/// 20 ms of transient at 2 us: `cargo test -p app write_charge_pump_example -- --ignored`
#[test]
#[ignore]
fn write_charge_pump_example() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
    let (_, t) = part_lib::EXAMPLES.iter().find(|(k, _)| *k == "ICL7660_DIP-8").unwrap();
    let ic: part_lib::PartDef = serde_json::from_str(t).unwrap();
    let mut s = sch_core::Schematic::default();
    let two = |s: &mut sch_core::Schematic, kind: Kind, at: (i32, i32), value: &str, a: &str, b: &str| {
        let i = s.add(kind, at, 1);
        s.components[i].value = value.into();
        let (p1, p2) = if matches!(kind, Kind::VSource) { ("+", "-") } else { ("1", "2") };
        label(s, i, p1, a);
        label(s, i, p2, b);
    };
    two(&mut s, Kind::VSource, (0, 0), "5", "VCC", "GND");
    let u = s.add_custom(ic.symbol(), &ic.default_value(), &ic.footprint_name(), (40, 0), 0);
    for (pin, net) in [("2", "CAP+"), ("3", "GND"), ("4", "CAP-"), ("5", "VNEG"), ("8", "VCC")] {
        label(&mut s, u, pin, net);
    }
    two(&mut s, Kind::Capacitor, (15, 25), "10u", "CAP+", "CAP-");
    two(&mut s, Kind::Capacitor, (65, 25), "10u", "GND", "VNEG");
    two(&mut s, Kind::Resistor, (80, 25), "470", "GND", "VNEG");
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
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
    let (_, t) = part_lib::EXAMPLES.iter().find(|(k, _)| *k == "MEJ2S0509SC_SIP-7").unwrap();
    let module: part_lib::PartDef = serde_json::from_str(t).unwrap();
    let mut s = sch_core::Schematic::default();
    let two = |s: &mut sch_core::Schematic, kind: Kind, at: (i32, i32), value: &str, a: &str, b: &str| {
        let i = s.add(kind, at, 1);
        s.components[i].value = value.into();
        let (p1, p2) = if matches!(kind, Kind::VSource) { ("+", "-") } else { ("1", "2") };
        label(s, i, p1, a);
        label(s, i, p2, b);
    };
    two(&mut s, Kind::VSource, (0, 0), "5", "VCC", "GND");
    two(&mut s, Kind::Capacitor, (20, 25), "4.7u", "VCC", "GND");
    let u = s.add_custom(module.symbol(), &module.default_value(), &module.footprint_name(), (45, 0), 0);
    for (pin, net) in [("1", "VCC"), ("2", "GND"), ("7", "V9"), ("5", "ISO0")] {
        label(&mut s, u, pin, net);
    }
    two(&mut s, Kind::Capacitor, (75, 25), "4.7u", "V9", "ISO0");
    two(&mut s, Kind::Resistor, (90, 25), "220", "V9", "ISO0");
    // about 0.4 W: a 2512 (1 W) part
    s.components.last_mut().unwrap().footprint = "R_2512".into();
    let mut v = serde_json::to_value(&s).unwrap();
    let settings = crate::schematic::SheetSettings { tran_stop: "1m".into(), tran_step: "0.2u".into(), tran_uic: true, ..Default::default() };
    crate::schematic::with_settings(&mut v, &settings);
    std::fs::write(root.join("isolated_dcdc_mej2.schjson"), serde_json::to_string_pretty(&v).unwrap()).unwrap();
}

/// Generates docs/examples/dual_supply.schjson: plus and minus 5 V for an op amp from two 9 V batteries in series (the middle
/// is GND), the LM7805 on the plus side and the MC7905 on the minus side with the data sheets' capacitors (330 nF and 100 nF;
/// 2.2 uF and 1 uF), and a TL072 inverting 1 V of 1 kHz by -3 (10 k and 30 k): its output swings both ways, to -3 V and +3 V,
/// which a single supply could not do. 5 ms of transient at 5 us:
/// `cargo test -p app write_dual_supply_example -- --ignored`
#[test]
#[ignore]
fn write_dual_supply_example() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
    let find = |n: &str| {
        let (_, t) = part_lib::EXAMPLES.iter().find(|(k, _)| *k == n).unwrap_or_else(|| panic!("{n}"));
        serde_json::from_str::<part_lib::PartDef>(t).unwrap()
    };
    let mut s = sch_core::Schematic::default();
    let two = |s: &mut sch_core::Schematic, kind: Kind, at: (i32, i32), value: &str, a: &str, b: &str| {
        let i = s.add(kind, at, 1);
        s.components[i].value = value.into();
        let (p1, p2) = if matches!(kind, Kind::VSource) { ("+", "-") } else { ("1", "2") };
        label(s, i, p1, a);
        label(s, i, p2, b);
    };
    two(&mut s, Kind::VSource, (0, -20), "9", "BATP", "GND");
    two(&mut s, Kind::VSource, (0, 20), "9", "GND", "BATN");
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
        two(&mut s, Kind::Capacitor, (x, y), value, a, b);
    }
    two(&mut s, Kind::VSource, (70, 30), "SIN(0 1 1k)", "SIG", "GND");
    two(&mut s, Kind::Resistor, (85, 0), "10k", "SIG", "INM");
    let amp = find("TL072_SOIC-8");
    let u3 = s.add_custom(amp.symbol(), &amp.default_value(), &amp.footprint_name(), (110, 0), 0);
    for (pin, net) in [("1", "OUT"), ("2", "INM"), ("3", "GND"), ("4", "VN"), ("8", "VP")] {
        label(&mut s, u3, pin, net);
    }
    two(&mut s, Kind::Resistor, (110, -25), "30k", "INM", "OUT");
    two(&mut s, Kind::Resistor, (135, 15), "10k", "OUT", "GND");
    let mut v = serde_json::to_value(&s).unwrap();
    let settings = crate::schematic::SheetSettings { tran_stop: "5m".into(), tran_step: "5u".into(), ..Default::default() };
    crate::schematic::with_settings(&mut v, &settings);
    std::fs::write(root.join("dual_supply.schjson"), serde_json::to_string_pretty(&v).unwrap()).unwrap();
}

/// Generates docs/examples/audio_lm386.schjson: the LM386 as the data sheet's figure 9-1 draws it (gain 20) on 6 V, a 440 Hz
/// sine of 50 mV in through 10 uF, the output through 250 uF into an 8 Ohm speaker (a resistor), the 10 Ohm + 47 nF from the
/// output to GND that keeps it stable, 10 uF on the bypass pin, and pins 1 and 8 brought out to a 10 uF that is not connected
/// to pin 8 (joining it gives the gain of 200). The sheet opens with 30 ms of transient at a 5 us step:
/// `cargo test -p app write_lm386_example -- --ignored`
#[test]
#[ignore]
fn write_lm386_example() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
    let (_, t) = part_lib::EXAMPLES.iter().find(|(k, _)| *k == "LM386N-1_DIP-8").unwrap();
    let ic: part_lib::PartDef = serde_json::from_str(t).unwrap();
    let mut s = sch_core::Schematic::default();
    let two = |s: &mut sch_core::Schematic, kind: Kind, at: (i32, i32), value: &str, a: &str, b: &str| {
        let i = s.add(kind, at, 1);
        s.components[i].value = value.into();
        let (p1, p2) = if matches!(kind, Kind::VSource) { ("+", "-") } else { ("1", "2") };
        label(s, i, p1, a);
        label(s, i, p2, b);
    };
    two(&mut s, Kind::VSource, (0, 0), "6", "VS", "GND");
    two(&mut s, Kind::VSource, (15, 0), "SIN(0 0.05 440) AC 1", "SRC", "GND");
    two(&mut s, Kind::Capacitor, (30, -15), "10u", "SRC", "IN");
    two(&mut s, Kind::Resistor, (30, 15), "10k", "IN", "GND");
    let u = s.add_custom(ic.symbol(), &ic.default_value(), &ic.footprint_name(), (60, 0), 0);
    for (pin, net) in [("1", "G1"), ("2", "GND"), ("3", "IN"), ("4", "GND"), ("5", "OUT"), ("6", "VS"), ("7", "BYP"), ("8", "G8")] {
        label(&mut s, u, pin, net);
    }
    two(&mut s, Kind::Capacitor, (40, 35), "10u", "BYP", "GND");
    two(&mut s, Kind::Capacitor, (55, 35), "10u", "G1", "NC");
    two(&mut s, Kind::Capacitor, (80, 30), "100n", "VS", "GND");
    two(&mut s, Kind::Resistor, (95, 15), "10", "OUT", "ZB");
    two(&mut s, Kind::Capacitor, (95, 35), "47n", "ZB", "GND");
    two(&mut s, Kind::Capacitor, (110, -15), "250u", "OUT", "SPK");
    two(&mut s, Kind::Resistor, (125, 0), "8", "SPK", "GND");
    let mut v = serde_json::to_value(&s).unwrap();
    let settings = crate::schematic::SheetSettings { tran_stop: "30m".into(), tran_step: "5u".into(), ..Default::default() };
    crate::schematic::with_settings(&mut v, &settings);
    std::fs::write(root.join("audio_lm386.schjson"), serde_json::to_string_pretty(&v).unwrap()).unwrap();
}

/// Generates docs/examples/motor_drv8833.schjson: a DC motor (4 Ohm and 1 mH) on the TI DRV8833's bridge A from 6 V, driven
/// forward (0 to 2 ms), braked (2 to 3 ms, both inputs high), reversed (3 to 5 ms) and let coast (5 to 6 ms) by two PULSE
/// sources. AISEN goes to GND through 0.2 Ohm, so the chopping holds the current near 1 A (6 V / 4.36 Ohm would be 1.4 A). The
/// data sheet's capacitors on VM, VINT and VCP. 6 ms of transient at 200 ns:
/// `cargo test -p app write_motor_drv8833_example -- --ignored`
#[test]
#[ignore]
fn write_motor_drv8833_example() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
    let find = |n: &str| {
        let (_, t) = part_lib::EXAMPLES.iter().find(|(k, _)| *k == n).unwrap_or_else(|| panic!("{n}"));
        serde_json::from_str::<part_lib::PartDef>(t).unwrap()
    };
    let mut s = sch_core::Schematic::default();
    for (x, value, net) in [(0, "6", "VM"), (15, "3.3", "3V3"), (30, "PULSE(0 3.3 0 1u 1u 3m 6m)", "AIN1"), (45, "PULSE(0 3.3 2m 1u 1u 3m 6m)", "AIN2")] {
        let v = s.add(Kind::VSource, (x, 0), 0);
        s.components[v].value = value.into();
        label(&mut s, v, "+", net);
        label(&mut s, v, "-", "GND");
    }
    let ic = find("DRV8833_HTSSOP-16");
    let u = s.add_custom(ic.symbol(), &ic.default_value(), &ic.footprint_name(), (85, 0), 0);
    let nets = [("1", "3V3"), ("2", "OUT1"), ("3", "SENSE"), ("4", "OUT2"), ("6", "GND"), ("9", "GND"), ("10", "GND"), ("11", "VCP"), ("12", "VM"), ("13", "GND"), ("14", "VINT"), ("15", "AIN2"), ("16", "AIN1")];
    for (pin, net) in nets {
        label(&mut s, u, pin, net);
    }
    for (x, y, value, a, b) in [(110, 30, "10u", "VM", "GND"), (125, 30, "2.2u", "VINT", "GND"), (140, 30, "10n", "VCP", "VM")] {
        let c = s.add(Kind::Capacitor, (x, y), 1);
        s.components[c].value = value.into();
        label(&mut s, c, "1", a);
        label(&mut s, c, "2", b);
    }
    let rs = s.add(Kind::Resistor, (85, 35), 1);
    s.components[rs].value = "0.2".into();
    label(&mut s, rs, "1", "SENSE");
    label(&mut s, rs, "2", "GND");
    let rm = s.add(Kind::Resistor, (125, -10), 0);
    s.components[rm].value = "4".into();
    label(&mut s, rm, "1", "OUT1");
    label(&mut s, rm, "2", "M");
    let lm = s.add(Kind::Inductor, (145, -10), 0);
    s.components[lm].value = "1m".into();
    label(&mut s, lm, "1", "M");
    label(&mut s, lm, "2", "OUT2");
    let mut v = serde_json::to_value(&s).unwrap();
    let settings = crate::schematic::SheetSettings { tran_stop: "6m".into(), tran_step: "200n".into(), tran_uic: true, ..Default::default() };
    crate::schematic::with_settings(&mut v, &settings);
    std::fs::write(root.join("motor_drv8833.schjson"), serde_json::to_string_pretty(&v).unwrap()).unwrap();
}

/// Generates docs/examples/triac_lamp.schjson: a 100 Ohm lamp on 100 V AC (141 V peak, 50 Hz) switched by a BT136-600E, whose
/// gate a MOC3021M fires through 360 Ohm from MT2 (the data sheet's basic driver circuit, 330 Ohm from the gate to MT1). The LED
/// gets 17 mA through 220 Ohm from a 5 V pulse from 2 to 32 ms (a microcontroller's pin). The AC side has its own reference (N),
/// apart from the LED's GND. 60 ms of transient at 20 us:
/// `cargo test -p app write_triac_lamp_example -- --ignored`
#[test]
#[ignore]
fn write_triac_lamp_example() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
    let find = |n: &str| {
        let (_, t) = part_lib::EXAMPLES.iter().find(|(k, _)| *k == n).unwrap_or_else(|| panic!("{n}"));
        serde_json::from_str::<part_lib::PartDef>(t).unwrap()
    };
    let mut s = sch_core::Schematic::default();
    let vled = s.add(Kind::VSource, (0, 0), 0);
    s.components[vled].value = "PULSE(0 5 2m 1u 1u 30m 100m)".into();
    label(&mut s, vled, "+", "PIN");
    label(&mut s, vled, "-", "GND");
    let rled = s.add(Kind::Resistor, (15, -10), 0);
    s.components[rled].value = "220".into();
    label(&mut s, rled, "1", "PIN");
    label(&mut s, rled, "2", "LED");
    let opto = find("MOC3021M_DIP-6");
    let u = s.add_custom(opto.symbol(), &opto.default_value(), &opto.footprint_name(), (40, 0), 0);
    for (pin, net) in [("1", "LED"), ("2", "GND"), ("4", "GATE"), ("6", "DRV")] {
        label(&mut s, u, pin, net);
    }
    let rg = s.add(Kind::Resistor, (65, -15), 1);
    s.components[rg].value = "360".into();
    label(&mut s, rg, "1", "T2");
    label(&mut s, rg, "2", "DRV");
    let rgk = s.add(Kind::Resistor, (65, 15), 1);
    s.components[rgk].value = "330".into();
    label(&mut s, rgk, "1", "GATE");
    label(&mut s, rgk, "2", "N");
    let triac = find("BT136-600E_TO-220");
    let q = s.add_custom(triac.symbol(), &triac.default_value(), &triac.footprint_name(), (85, 0), 0);
    for (pin, net) in [("1", "N"), ("2", "T2"), ("3", "GATE")] {
        label(&mut s, q, pin, net);
    }
    let lamp = s.add(Kind::Resistor, (100, -20), 1);
    s.components[lamp].value = "100".into();
    label(&mut s, lamp, "1", "AC");
    label(&mut s, lamp, "2", "T2");
    let vac = s.add(Kind::VSource, (120, 0), 0);
    s.components[vac].value = "SIN(0 141 50)".into();
    label(&mut s, vac, "+", "AC");
    label(&mut s, vac, "-", "N");
    let mut v = serde_json::to_value(&s).unwrap();
    let settings = crate::schematic::SheetSettings { tran_stop: "60m".into(), tran_step: "20u".into(), tran_uic: true, ..Default::default() };
    crate::schematic::with_settings(&mut v, &settings);
    std::fs::write(root.join("triac_lamp.schjson"), serde_json::to_string_pretty(&v).unwrap()).unwrap();
}

/// Generates docs/examples/crd_led.schjson: a red LED fed through a current regulating diode (E-103, 10 mA) next to the same LED
/// with a 1.2 kOhm resistor, the supply rising from 0 to 24 V in 24 ms (1 ms = 1 V):
/// `cargo test -p app write_crd_led_example -- --ignored`
#[test]
#[ignore]
fn write_crd_led_example() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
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

/// Generates docs/examples/reset_max809.schjson: a 5 V supply that comes up, sags to 4.2 V for 50 ms and comes back, watched by a
/// MAX809M (4.38 V). 1.2 s of transient:
/// `cargo test -p app write_reset_max809_example -- --ignored`
#[test]
#[ignore]
fn write_reset_max809_example() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
    let mut s = sch_core::Schematic::default();
    let v1 = s.add(Kind::VSource, (0, 10), 0);
    s.components[v1].value = "PWL(0 0 50m 5 600m 5 610m 4.2 660m 4.2 670m 5)".into();
    label(&mut s, v1, "+", "VCC");
    label(&mut s, v1, "-", "GND");
    let p = part_lib::supervisor::bundled_parts().iter().find(|p| p.name == "MAX809M").unwrap();
    let u = s.add_custom(p.symbol(), &p.default_value(), &p.footprint_name(), (24, 10), 0);
    for (pin, net) in [("3", "VCC"), ("2", "RESET"), ("1", "GND")] {
        label(&mut s, u, pin, net);
    }
    // the microcontroller's reset pin: its pull-up
    let r = s.add(Kind::Resistor, (44, 10), 0);
    s.components[r].value = "50k".into();
    label(&mut s, r, "1", "VCC");
    label(&mut s, r, "2", "RESET");
    let mut v = serde_json::to_value(&s).unwrap();
    let settings = crate::schematic::SheetSettings { tran_stop: "1.2".into(), tran_step: "1m".into(), ..Default::default() };
    crate::schematic::with_settings(&mut v, &settings);
    std::fs::write(root.join("reset_max809.schjson"), serde_json::to_string_pretty(&v).unwrap()).unwrap();
}

/// Generates docs/examples/relay_srd.schjson: a 3.3 V pin turns the coil of an SRD-05VDC-SL-C on through a PN2222A, its contact
/// moves 12 V from one lamp (an LED with a resistor) to the other. 60 ms of transient:
/// `cargo test -p app write_relay_srd_example -- --ignored`
#[test]
#[ignore]
fn write_relay_srd_example() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
    let lib = |name: &str| -> part_lib::PartDef { part_lib::EXAMPLES.iter().filter_map(|(_, t)| serde_json::from_str::<part_lib::PartDef>(t).ok()).find(|p| p.name == name).unwrap() };
    let mut s = sch_core::Schematic::default();
    for (y, value, net) in [(0, "5", "V5"), (16, "PULSE(0 3.3 5m 1u 1u 30m 100m)", "PIN"), (32, "12", "V12")] {
        let v = s.add(Kind::VSource, (0, y), 0);
        s.components[v].value = value.into();
        label(&mut s, v, "+", net);
        label(&mut s, v, "-", "GND");
    }
    let relay = part_lib::relay::bundled_parts().iter().find(|p| p.name == "SRD-05VDC-SL-C").unwrap();
    let k = s.add_custom(relay.symbol(), &relay.default_value(), &relay.footprint_name(), (50, 8), 0);
    for (pin, net) in [("2", "V5"), ("5", "COIL"), ("1", "V12"), ("3", "ON"), ("4", "OFF")] {
        label(&mut s, k, pin, net);
    }
    let q = lib("PN2222A");
    let q1 = s.add_custom(q.symbol(), &q.default_value(), &q.footprint_name(), (30, 24), 0);
    for (name, net) in [("B", "BASE"), ("C", "COIL"), ("E", "GND")] {
        let pin = q.pins.iter().find(|p| p.name == name).unwrap().number.clone();
        label(&mut s, q1, &pin, net);
    }
    let d = lib("1N4007");
    let d1 = s.add_custom(d.symbol(), &d.default_value(), &d.footprint_name(), (30, 0), 0);
    label(&mut s, d1, "A", "COIL");
    label(&mut s, d1, "K", "V5");
    let rb = s.add(Kind::Resistor, (16, 24), 0);
    s.components[rb].value = "330".into();
    label(&mut s, rb, "1", "PIN");
    label(&mut s, rb, "2", "BASE");
    for (y, from, mid) in [(0, "ON", "LED1"), (20, "OFF", "LED2")] {
        let r = s.add(Kind::Resistor, (72, y), 0);
        s.components[r].value = "1k".into();
        s.components[r].footprint = "R_Axial_10.16".into();
        label(&mut s, r, "1", from);
        label(&mut s, r, "2", mid);
        let l = s.add(Kind::Led, (92, y), 0);
        label(&mut s, l, "A", mid);
        label(&mut s, l, "K", "GND");
    }
    let mut v = serde_json::to_value(&s).unwrap();
    let settings = crate::schematic::SheetSettings { tran_stop: "60m".into(), tran_step: "100u".into(), ..Default::default() };
    crate::schematic::with_settings(&mut v, &settings);
    std::fs::write(root.join("relay_srd.schjson"), serde_json::to_string_pretty(&v).unwrap()).unwrap();
}

/// Generates docs/examples/ac_input_protection.schjson: the entry of a device on 100 V AC (141 V peak, 50 Hz): a 1 kV surge on the
/// top of the wave comes through 10 Ohm of wiring, a MOV-14D271K varistor holds it near 455 V, an X2 capacitor (0.1 uF) lies across
/// the line with its 1 MOhm discharge resistor, a Y2 capacitor (4700 pF) goes to the earthed case. 20 ms of transient at 5 us:
/// `cargo test -p app write_ac_input_protection_example -- --ignored`
#[test]
#[ignore]
fn write_ac_input_protection_example() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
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

/// Generates docs/examples/buck_mp1584.schjson: the MPS MP1584EN, the buck of the small cheap step-down modules, as the data
/// sheet's figure 4 (5 V): 12 V in, EN from the divider 100 k / 24.9 k (on above about 7.5 V), FREQ 100 k (900 kHz), BST 100 nF,
/// a 1N5819 catch diode, 15 uH, 22 uF, R1 210 k and R2 40.2 k (0.8 V x 6.22 = 5 V), COMP 100 k + 150 pF; a 1 A current source as the load. The
/// sheet opens with 2.5 ms of transient at 20 ns (a fiftieth of a cycle): `cargo test -p app write_buck_mp1584_example -- --ignored`
#[test]
#[ignore]
fn write_buck_mp1584_example() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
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

/// The sketch of the Arduino pot sample: the knob on A0 sets the LED on D9 (analogWrite), and the reading goes to the serial monitor.
pub const ARDUINO_POT_SKETCH: &str = "// A0 につないだボリュームを読んで、D9 の LED の明るさにします
void setup() {
  Serial.begin(9600);
  pinMode(9, OUTPUT);
}

void loop() {
  int v = analogRead(A0);   // 0〜1023
  analogWrite(9, v / 4);    // 0〜255
  Serial.println(v);
  delay(200);
}
";

/// The sketch of the Mega sample: a light running along the LEDs on D22, D24, D26, D28, its pace set by the knob on A8.
const ARDUINO_MEGA_SKETCH: &str = "// D22・D24・D26・D28 の LED を順に点ける流れる光。A8 のボリュームで速さが変わります
void setup() {
  Serial.begin(9600);
  for (int k = 0; k < 4; k++) {
    pinMode(22 + 2 * k, OUTPUT);
  }
}

void loop() {
  for (int k = 0; k < 4; k++) {
    int wait = map(analogRead(A8), 0, 1023, 50, 500);
    digitalWrite(22 + 2 * k, HIGH);
    delay(wait);
    digitalWrite(22 + 2 * k, LOW);
  }
  Serial.println(analogRead(A8));
}
";

/// The Arduino Mega sample (W5 ③): four LEDs (330 ohm each) on D22, D24, D26, D28 and a potentiometer on A8, a light running
/// along them. The Mega stays beside the breadboard, wired to it. `cargo test -p app write_arduino_mega_example -- --ignored`
#[test]
#[ignore]
fn write_arduino_mega_example() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
    let mega = library_part("ARDUINO_MEGA");
    let mut s = sch_core::Schematic::default();
    let u = s.add_custom(mega.symbol(), &mega.default_value(), &mega.footprint_name(), (20, 0), 0);
    let number = |name: &str| mega.pins.iter().find(|p| p.name == name).map(|p| p.number.clone()).unwrap();
    // a label out to the side of the pin (label_pin goes up or down from a pin far from the middle, through its neighbours)
    let label_pin = |s: &mut sch_core::Schematic, idx: usize, pin: &str, text: &str| {
        let (_, pt) = s.components[idx].pins().into_iter().find(|(n, _)| n == pin).unwrap();
        let end = (pt.0 + 3 * (pt.0 - s.components[idx].pos.0).signum(), pt.1);
        s.wires.push(sch_core::Wire { a: pt, b: end });
        s.labels.push(sch_core::Label { pos: end, text: text.into() });
    };
    label_pin(&mut s, u, &number("GND"), "GND");
    label_pin(&mut s, u, &number("5V"), "5V");
    for k in 0..4 {
        let (pin, out, a) = (format!("D{}", 22 + 2 * k), format!("L{k}"), format!("A{k}"));
        label_pin(&mut s, u, &number(&pin), &out);
        let r = s.add(Kind::Resistor, (90, -30 + 20 * k), 1);
        s.components[r].value = "330".into();
        super::label_pin(&mut s, r, "1", &out);
        super::label_pin(&mut s, r, "2", &a);
        let d = s.add(Kind::Led, (110, -30 + 20 * k), 1);
        super::label_pin(&mut s, d, "A", &a);
        super::label_pin(&mut s, d, "K", "GND");
    }
    let vr = s.add(Kind::Pot, (-30, 0), 1);
    s.components[vr].value = "10k POS=30".into();
    super::label_pin(&mut s, vr, "1", "5V");
    super::label_pin(&mut s, vr, "2", "KNOB");
    super::label_pin(&mut s, vr, "3", "GND");
    label_pin(&mut s, u, &number("A8"), "KNOB");
    let mut v = serde_json::to_value(&s).unwrap();
    let settings = crate::schematic::SheetSettings { sketches: [(s.components[u].refdes.clone(), ARDUINO_MEGA_SKETCH.to_string())].into_iter().collect(), ..Default::default() };
    crate::schematic::with_settings(&mut v, &settings);
    std::fs::write(root.join("arduino_mega.schjson"), serde_json::to_string_pretty(&v).unwrap()).unwrap();
}

/// The sketch of the Uno sample: the LEDs on D3, D5, D6 (PWM pins) brighten and dim in turn, the pace set by the knob on A0.
const ARDUINO_UNO_SKETCH: &str = "// D3・D5・D6 の LED を順に、だんだん明るく・暗くします (analogWrite)。A0 のボリュームで速さが変わります
const int leds[3] = {3, 5, 6};

void setup() {
  Serial.begin(9600);
  for (int k = 0; k < 3; k++) {
    pinMode(leds[k], OUTPUT);
  }
}

void loop() {
  for (int k = 0; k < 3; k++) {
    int wait = map(analogRead(A0), 0, 1023, 2, 20);
    for (int b = 0; b <= 255; b += 15) {
      analogWrite(leds[k], b);
      delay(wait);
    }
    for (int b = 255; b >= 0; b -= 15) {
      analogWrite(leds[k], b);
      delay(wait);
    }
  }
  Serial.println(analogRead(A0));
}
";

/// The Arduino Uno sample: three LEDs (330 ohm each) on D3, D5, D6 fading in turn, their pace set by the potentiometer on A0.
/// The Uno stays beside the breadboard, wired to it like the Mega. `cargo test -p app write_arduino_uno_example -- --ignored`
#[test]
#[ignore]
fn write_arduino_uno_example() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
    let uno = library_part("ARDUINO_UNO");
    let mut s = sch_core::Schematic::default();
    let u = s.add_custom(uno.symbol(), &uno.default_value(), &uno.footprint_name(), (20, 0), 0);
    let number = |name: &str| uno.pins.iter().find(|p| p.name == name).map(|p| p.number.clone()).unwrap();
    let label_pin = |s: &mut sch_core::Schematic, idx: usize, pin: &str, text: &str| {
        let (_, pt) = s.components[idx].pins().into_iter().find(|(n, _)| n == pin).unwrap();
        let end = (pt.0 + 3 * (pt.0 - s.components[idx].pos.0).signum(), pt.1);
        s.wires.push(sch_core::Wire { a: pt, b: end });
        s.labels.push(sch_core::Label { pos: end, text: text.into() });
    };
    label_pin(&mut s, u, &number("GND"), "GND");
    label_pin(&mut s, u, &number("5V"), "5V");
    for (k, pin) in ["D3", "D5", "D6"].into_iter().enumerate() {
        let (out, a) = (format!("L{k}"), format!("A{k}"));
        label_pin(&mut s, u, &number(pin), &out);
        let r = s.add(Kind::Resistor, (90, -20 + 20 * k as i32), 1);
        s.components[r].value = "330".into();
        super::label_pin(&mut s, r, "1", &out);
        super::label_pin(&mut s, r, "2", &a);
        let d = s.add(Kind::Led, (110, -20 + 20 * k as i32), 1);
        super::label_pin(&mut s, d, "A", &a);
        super::label_pin(&mut s, d, "K", "GND");
    }
    let vr = s.add(Kind::Pot, (-30, 0), 1);
    s.components[vr].value = "10k POS=30".into();
    super::label_pin(&mut s, vr, "1", "5V");
    super::label_pin(&mut s, vr, "2", "KNOB");
    super::label_pin(&mut s, vr, "3", "GND");
    label_pin(&mut s, u, &number("A0"), "KNOB");
    let mut v = serde_json::to_value(&s).unwrap();
    let settings = crate::schematic::SheetSettings { sketches: [(s.components[u].refdes.clone(), ARDUINO_UNO_SKETCH.to_string())].into_iter().collect(), ..Default::default() };
    crate::schematic::with_settings(&mut v, &settings);
    std::fs::write(root.join("arduino_uno.schjson"), serde_json::to_string_pretty(&v).unwrap()).unwrap();
}

/// The sketch of the SHT31 sample: the temperature and humidity read over I2C every second, the LED on D13 lit from 28 degrees.
pub const ARDUINO_SHT31_SKETCH: &str = "// SHT31 (I2C、アドレス 0x44) で温度と湿度を測って、シリアルモニタに出します。
// 28 ℃ 以上で D13 の LED を点けます (ファンを回す代わり)。試作のタブの「周りの温度」「周りの湿度」で変わります
#include <Wire.h>

const byte SHT = 0x44;

// センサーが付けてくる CRC (データが壊れていないかの印) を計算します
byte crc8(const byte *d, byte n) {
  byte crc = 0xFF;
  for (byte i = 0; i < n; i++) {
    crc ^= d[i];
    for (byte b = 0; b < 8; b++) crc = (crc & 0x80) ? (crc << 1) ^ 0x31 : crc << 1;
  }
  return crc;
}

// 1 回測ります。センサーが応答しないか、データが壊れていたら false
bool readSht(float &t, float &rh) {
  Wire.beginTransmission(SHT);
  Wire.write(0x24);  // 測定のコマンド 0x2400 (繰り返し精度 高)
  Wire.write(0x00);
  if (Wire.endTransmission() != 0) return false;
  delay(15);         // 測り終わるまで待つ
  if (Wire.requestFrom(SHT, (byte)6) != 6) return false;
  byte d[6];
  for (byte i = 0; i < 6; i++) d[i] = Wire.read();
  if (crc8(d, 2) != d[2] || crc8(d + 3, 2) != d[5]) return false;
  t = -45 + 175.0 * ((word)d[0] << 8 | d[1]) / 65535.0;
  rh = 100.0 * ((word)d[3] << 8 | d[4]) / 65535.0;
  return true;
}

void setup() {
  Serial.begin(9600);
  Wire.begin();
  pinMode(13, OUTPUT);
}

void loop() {
  float t, rh;
  if (readSht(t, rh)) {
    Serial.print(\"t=\");
    Serial.print(t, 1);
    Serial.print(\" C  rh=\");
    Serial.print(rh, 1);
    Serial.println(\" %\");
    digitalWrite(13, t >= 28 ? HIGH : LOW);
  } else {
    Serial.println(\"no answer from SHT31 (wiring, supply, pull-ups?)\");
  }
  delay(1000);
}
";

/// The sketch of the servo sample: the knob on A0 sets the servo's angle on D9 (Arduino's Servo library).
pub const ARDUINO_SERVO_SKETCH: &str = "// A0 のボリュームを回すと、D9 のサーボが同じだけ回ります (Servo ライブラリ)
#include <Servo.h>

Servo servo;

void setup() {
  Serial.begin(9600);
  servo.attach(9);
}

void loop() {
  int angle = map(analogRead(A0), 0, 1023, 0, 180);
  servo.write(angle);   // 0〜180 度
  Serial.println(angle);
  delay(100);
}
";

/// The servo sample (W5 ⑤): a micro servo on the Nano's D9 (powered from its 5 V), a potentiometer on A0 setting its angle,
/// run as the real chip's instructions (the Servo library). `cargo test -p app write_arduino_servo_example -- --ignored`
#[test]
#[ignore]
fn write_arduino_servo_example() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
    let nano = library_part("ARDUINO_NANO");
    let servo = library_part("MICRO_SERVO");
    let mut s = sch_core::Schematic::default();
    let u = s.add_custom(nano.symbol(), &nano.default_value(), &nano.footprint_name(), (20, 0), 0);
    let number = |name: &str| nano.pins.iter().find(|p| p.name == name).map(|p| p.number.clone()).unwrap();
    label_pin(&mut s, u, &number("D9"), "SIG");
    label_pin(&mut s, u, &number("A0"), "KNOB");
    label_pin(&mut s, u, "4", "GND");
    label_pin(&mut s, u, "29", "GND");
    label_pin(&mut s, u, &number("5V"), "5V");
    let m = s.add_custom(servo.symbol(), &servo.default_value(), &servo.footprint_name(), (70, 0), 0);
    label_pin(&mut s, m, "1", "GND");
    label_pin(&mut s, m, "2", "5V");
    label_pin(&mut s, m, "3", "SIG");
    let vr = s.add(Kind::Pot, (-20, 0), 1);
    s.components[vr].value = "10k POS=30".into();
    label_pin(&mut s, vr, "1", "5V");
    label_pin(&mut s, vr, "2", "KNOB");
    label_pin(&mut s, vr, "3", "GND");
    let mut v = serde_json::to_value(&s).unwrap();
    let refdes = s.components[u].refdes.clone();
    let settings = crate::schematic::SheetSettings {
        sketches: [(refdes.clone(), ARDUINO_SERVO_SKETCH.to_string())].into_iter().collect(),
        sketch_real: [refdes].into_iter().collect(),
        ..Default::default()
    };
    crate::schematic::with_settings(&mut v, &settings);
    std::fs::write(root.join("arduino_servo.schjson"), serde_json::to_string_pretty(&v).unwrap()).unwrap();
}

/// The sketch of the ATtiny85 sample: the LED on PB1 blinks, the knob on A1 (PB2) sets how fast.
pub const ATTINY85_SKETCH: &str = "// ATtiny85 の PB1 の LED を点滅させます。A1 (PB2) のボリュームで速さが変わります
// ATtiny85 には USB が無いので、8 番 (VCC) と 4 番 (GND) に電源をつなぎます
void setup() {
  pinMode(1, OUTPUT);
}

void loop() {
  int wait = map(analogRead(A1), 0, 1023, 50, 500);
  digitalWrite(1, HIGH);
  delay(wait);
  digitalWrite(1, LOW);
  delay(wait);
}
";

/// The running light of the textbooks on a 9 V battery: an LMC555 (about 14 Hz) clocks a CD4017B, whose Q4 goes back to RESET, so that four
/// LEDs light one after the other; and a TL494 whose two outputs work in turn at 5 kHz, their width set by the voltage on DTC.
/// `cargo test -p app write_classic_ic_examples -- --ignored`
#[test]
#[ignore]
fn write_classic_ic_examples() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
    let chip = |s: &mut sch_core::Schematic, name: &str, at: (i32, i32), pins: &[(&str, &str)]| {
        let p = library_part(name);
        let u = s.add_custom(p.symbol(), &p.default_value(), &p.footprint_name(), at, 0);
        for (pin, net) in pins {
            label_ic(s, u, pin, net);
        }
        // the pins left open on purpose
        for (n, _) in s.components[u].pins() {
            if !pins.iter().any(|(p, _)| *p == n) {
                s.no_connects.push((s.components[u].refdes.clone(), n));
            }
        }
    };
    let two = |s: &mut sch_core::Schematic, kind: Kind, value: &str, at: (i32, i32), a: (&str, &str), b: (&str, &str)| {
        let c = s.add(kind, at, 0);
        if !value.is_empty() {
            s.components[c].value = value.into();
        }
        label_pin(s, c, a.0, a.1);
        label_pin(s, c, b.0, b.1);
    };
    let save = |s: &sch_core::Schematic, name: &str, stop: &str, step: &str| {
        let mut v = serde_json::to_value(s).unwrap();
        let settings = crate::schematic::SheetSettings { tran_stop: stop.into(), tran_step: step.into(), ..Default::default() };
        crate::schematic::with_settings(&mut v, &settings);
        std::fs::write(root.join(name), serde_json::to_string_pretty(&v).unwrap()).unwrap();
    };
    let mut s = sch_core::Schematic::default();
    two(&mut s, Kind::VSource, "9", (-45, 0), ("+", "9V"), ("-", "GND"));
    chip(&mut s, "LMC555", (-10, 0), &[("8", "9V"), ("4", "9V"), ("1", "GND"), ("5", "CONT"), ("7", "DIS"), ("6", "CAP"), ("2", "CAP"), ("3", "CLK")]);
    two(&mut s, Kind::Resistor, "10k", (-15, 25), ("1", "9V"), ("2", "DIS"));
    two(&mut s, Kind::Resistor, "47k", (10, 25), ("1", "DIS"), ("2", "CAP"));
    two(&mut s, Kind::Capacitor, "1u", (35, 25), ("1", "CAP"), ("2", "GND"));
    two(&mut s, Kind::Capacitor, "10n", (-40, 25), ("1", "CONT"), ("2", "GND"));
    chip(&mut s, "CD4017B", (30, 0), &[("16", "9V"), ("8", "GND"), ("14", "CLK"), ("13", "GND"), ("15", "Q4"), ("3", "Q0"), ("2", "Q1"), ("4", "Q2"), ("7", "Q3"), ("10", "Q4")]);
    for k in 0..4 {
        let y = -15 + 10 * k;
        two(&mut s, Kind::Resistor, "1k", (65, y), ("1", &format!("Q{k}")), ("2", &format!("L{k}")));
        two(&mut s, Kind::Led, "", (90, y), ("A", &format!("L{k}")), ("K", "GND"));
    }
    save(&s, "led_chaser_4017.schjson", "0.6", "0.5m");

    let mut s = sch_core::Schematic::default();
    two(&mut s, Kind::VSource, "PWL(0 0 50u 12)", (-50, 0), ("+", "12V"), ("-", "GND"));
    two(&mut s, Kind::VSource, "PWL(0 0 0.5m 0 3m 2.8)", (-50, 25), ("+", "DTC"), ("-", "GND"));
    chip(&mut s, "TL494", (0, 0), &[("12", "12V"), ("7", "GND"), ("1", "GND"), ("16", "GND"), ("2", "REF"), ("15", "REF"), ("14", "REF"), ("13", "REF"), ("4", "DTC"), ("5", "CT"), ("6", "RT"), ("8", "OUT1"), ("11", "OUT2"), ("9", "GND"), ("10", "GND")]);
    two(&mut s, Kind::Resistor, "12k", (-25, 30), ("1", "RT"), ("2", "GND"));
    two(&mut s, Kind::Capacitor, "10n", (0, 30), ("1", "CT"), ("2", "GND"));
    two(&mut s, Kind::Resistor, "1k", (40, -5), ("1", "12V"), ("2", "OUT1"));
    two(&mut s, Kind::Resistor, "1k", (40, 10), ("1", "12V"), ("2", "OUT2"));
    save(&s, "tl494_pwm.schjson", "3m", "2u");
}

/// The sketch of the EEPROM sample: how often the chip was started, kept in a 24LC256 (avr-sim's tests/firmware/boot_count.ino).
pub const BOOT_COUNT_SKETCH: &str = include_str!("../../../avr-sim/tests/firmware/boot_count.ino");

/// The EEPROM sample: a bare ATmega328P-PU on 5 V with its crystal, and a 24LC256 on its I2C bus that keeps the count of the starts; the LED
/// on D13 blinks that many times. The real instructions run. `cargo test -p app write_eeprom_boot_count_example -- --ignored`
#[test]
#[ignore]
fn write_eeprom_boot_count_example() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
    let mut s = sch_core::Schematic::default();
    let v1 = s.add(Kind::VSource, (-50, 0), 0);
    s.components[v1].value = "5".into();
    label_pin(&mut s, v1, "+", "5V");
    label_pin(&mut s, v1, "-", "GND");
    let chip = |s: &mut sch_core::Schematic, name: &str, at: (i32, i32), pins: &[(&str, &str)]| {
        let p = library_part(name);
        let u = s.add_custom(p.symbol(), &p.default_value(), &p.footprint_name(), at, 0);
        for (pin, net) in pins {
            label_ic(s, u, pin, net);
        }
        // the pins left open on purpose
        for (n, _) in s.components[u].pins() {
            if !pins.iter().any(|(p, _)| *p == n) {
                s.no_connects.push((s.components[u].refdes.clone(), n));
            }
        }
        s.components[u].refdes.clone()
    };
    let u1 = chip(&mut s, "ATMEGA328P-PU", (0, 0), &[("7", "5V"), ("20", "5V"), ("8", "GND"), ("22", "GND"), ("1", "RESET"), ("9", "X1"), ("10", "X2"), ("19", "OUT"), ("27", "SDA"), ("28", "SCL")]);
    chip(&mut s, "24LC256-I/P", (55, -5), &[("8", "5V"), ("4", "GND"), ("1", "GND"), ("2", "GND"), ("3", "GND"), ("7", "GND"), ("5", "SDA"), ("6", "SCL")]);
    let x = part_lib::crystal::bundled_parts().iter().find(|p| p.name.starts_with("HC49US-16")).unwrap();
    let y = s.add_custom(x.symbol(), &x.default_value(), &x.footprint_name(), (-5, 65), 0);
    label_pin(&mut s, y, "1", "X1");
    label_pin(&mut s, y, "2", "X2");
    for (value, at, a, b) in [("10k", (-50, 30), "5V", "RESET"), ("4.7k", (55, 20), "5V", "SDA"), ("4.7k", (55, 30), "5V", "SCL"), ("330", (55, 40), "OUT", "LEDA")] {
        let r = s.add(Kind::Resistor, at, 0);
        s.components[r].value = value.into();
        label_pin(&mut s, r, "1", a);
        label_pin(&mut s, r, "2", b);
    }
    let d = s.add(Kind::Led, (80, 40), 0);
    label_pin(&mut s, d, "A", "LEDA");
    label_pin(&mut s, d, "K", "GND");
    for (value, at, a) in [("100n", (-50, 45), "5V"), ("22p", (-20, 45), "X1"), ("22p", (10, 45), "X2")] {
        let c = s.add(Kind::Capacitor, at, 0);
        s.components[c].value = value.into();
        label_pin(&mut s, c, "1", a);
        label_pin(&mut s, c, "2", "GND");
    }
    let mut v = serde_json::to_value(&s).unwrap();
    let settings = crate::schematic::SheetSettings {
        sketches: [(u1.clone(), BOOT_COUNT_SKETCH.to_string())].into_iter().collect(),
        sketch_real: [u1].into_iter().collect(),
        ..Default::default()
    };
    crate::schematic::with_settings(&mut v, &settings);
    std::fs::write(root.join("eeprom_boot_count.schjson"), serde_json::to_string_pretty(&v).unwrap()).unwrap();
}

/// The sketches of the samples with a part on the I2C bus (avr-sim's tests/firmware), and of the stepping motor.
pub const IO_EXPANDER_SKETCH: &str = include_str!("../../../avr-sim/tests/firmware/io_expander.ino");
pub const CLOCK_SKETCH: &str = include_str!("../../../avr-sim/tests/firmware/clock.ino");
pub const STEPPER_SKETCH: &str = "// 28BYJ-48 (小さいステッピングモーター) を ULN2003A で回します。
// D8〜D11 を順に High にすると、コイルに順に電流が流れて 1 歩ずつ回ります。A0 のボリュームで速さが変わります
int pins[] = {8, 9, 10, 11};
int stepNo = 0;

// 8 つの段の表: どのコイルを入れるか (下の桁から D8、D9、D10、D11)
int table[] = {1, 3, 2, 6, 4, 12, 8, 9};

void setup() {
  for (int i = 0; i < 4; i++) {
    pinMode(pins[i], OUTPUT);
  }
}

void loop() {
  int coils = table[stepNo];
  for (int i = 0; i < 4; i++) {
    digitalWrite(pins[i], coils % 2);   // いちばん下の桁を見て
    coils = coils / 2;                  // 1 桁ずらす
  }
  stepNo = stepNo + 1;
  if (stepNo == 8) stepNo = 0;
  delay(map(analogRead(A0), 0, 1023, 2, 200));
}
";

/// The samples of the I2C parts and the stepping motor, each with an Arduino Nano: a port expander MCP23017 (four LEDs and a button on it), a
/// clock DS1307 with its crystal and battery, and a 28BYJ-48 behind a ULN2003A; and the LM2577 boosting 5 V to 12 V.
/// `cargo test -p app write_bus_part_examples -- --ignored`
#[test]
#[ignore]
fn write_bus_part_examples() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
    let chip = |s: &mut sch_core::Schematic, p: &part_lib::PartDef, at: (i32, i32), pins: &[(&str, &str)]| {
        let u = s.add_custom(p.symbol(), &p.default_value(), &p.footprint_name(), at, 0);
        for (name, net) in pins {
            let n = p.pins.iter().find(|q| q.name == *name || q.number == *name).unwrap_or_else(|| panic!("{} {name}", p.name)).number.clone();
            label_ic(s, u, &n, net);
        }
        // the pins left open on purpose
        for (n, _) in s.components[u].pins() {
            if !pins.iter().any(|(q, _)| *q == n || p.pins.iter().any(|d| d.number == n && d.name == *q)) {
                s.no_connects.push((s.components[u].refdes.clone(), n));
            }
        }
        s.components[u].refdes.clone()
    };
    let two = |s: &mut sch_core::Schematic, kind: Kind, value: &str, at: (i32, i32), a: (&str, &str), b: (&str, &str)| {
        let c = s.add(kind, at, 0);
        if !value.is_empty() {
            s.components[c].value = value.into();
        }
        label_pin(s, c, a.0, a.1);
        label_pin(s, c, b.0, b.1);
        c
    };
    let save = |s: &sch_core::Schematic, name: &str, settings: crate::schematic::SheetSettings| {
        let mut v = serde_json::to_value(s).unwrap();
        crate::schematic::with_settings(&mut v, &settings);
        std::fs::write(root.join(name), serde_json::to_string_pretty(&v).unwrap()).unwrap();
    };
    let sketch = |u: &str, text: &str, real: bool| crate::schematic::SheetSettings {
        sketches: [(u.to_string(), text.to_string())].into_iter().collect(),
        sketch_real: real.then(|| u.to_string()).into_iter().collect(),
        ..Default::default()
    };
    let nano = library_part("ARDUINO_NANO");

    // the port expander
    let mut s = sch_core::Schematic::default();
    let u = chip(&mut s, &nano, (0, 0), &[("5V", "5V"), ("4", "GND"), ("29", "GND"), ("A4", "SDA"), ("A5", "SCL")]);
    chip(
        &mut s,
        &library_part("MCP23017-E/SP"),
        (65, 0),
        &[("VDD", "5V"), ("VSS", "GND"), ("SCL", "SCL"), ("SDA", "SDA"), ("RESET", "5V"), ("A0", "GND"), ("A1", "GND"), ("A2", "GND"), ("GPA0", "Q0"), ("GPA1", "Q1"), ("GPA2", "Q2"), ("GPA3", "Q3"), ("GPB0", "BTN")],
    );
    for k in 0..4 {
        let y = -20 + 10 * k;
        two(&mut s, Kind::Resistor, "330", (105, y), ("1", &format!("Q{k}")), ("2", &format!("L{k}")));
        two(&mut s, Kind::Led, "", (130, y), ("A", &format!("L{k}")), ("K", "GND"));
    }
    chip(&mut s, &library_part("SW_PUSH"), (110, 25), &[("1", "BTN"), ("2", "GND")]);
    two(&mut s, Kind::Resistor, "4.7k", (0, 40), ("1", "5V"), ("2", "SDA"));
    two(&mut s, Kind::Resistor, "4.7k", (0, 50), ("1", "5V"), ("2", "SCL"));
    two(&mut s, Kind::Capacitor, "100n", (65, 40), ("1", "5V"), ("2", "GND"));
    save(&s, "io_expander_mcp23017.schjson", sketch(&u, IO_EXPANDER_SKETCH, true));

    // the clock
    let mut s = sch_core::Schematic::default();
    let u = chip(&mut s, &nano, (0, 0), &[("5V", "5V"), ("4", "GND"), ("29", "GND"), ("A4", "SDA"), ("A5", "SCL"), ("D13", "OUT")]);
    chip(&mut s, &library_part("DS1307"), (65, 0), &[("VCC", "5V"), ("GND", "GND"), ("SCL", "SCL"), ("SDA", "SDA"), ("X1", "X1"), ("X2", "X2"), ("VBAT", "BAT")]);
    let x = part_lib::crystal::bundled_parts().iter().find(|p| p.name == "C-001R" || p.name.starts_with("C-001R 32.768")).unwrap_or_else(|| panic!("{:?}", part_lib::crystal::bundled_parts().iter().map(|p| &p.name).collect::<Vec<_>>()));
    chip(&mut s, x, (65, 25), &[("1", "X1"), ("2", "X2")]);
    chip(&mut s, &library_part("CR2032"), (100, 0), &[("+", "BAT"), ("-", "GND")]);
    two(&mut s, Kind::Resistor, "330", (100, 25), ("1", "OUT"), ("2", "LEDA"));
    two(&mut s, Kind::Led, "", (125, 25), ("A", "LEDA"), ("K", "GND"));
    two(&mut s, Kind::Resistor, "4.7k", (0, 40), ("1", "5V"), ("2", "SDA"));
    two(&mut s, Kind::Resistor, "4.7k", (0, 50), ("1", "5V"), ("2", "SCL"));
    two(&mut s, Kind::Capacitor, "100n", (65, 40), ("1", "5V"), ("2", "GND"));
    save(&s, "clock_ds1307.schjson", sketch(&u, CLOCK_SKETCH, true));

    // the stepping motor
    let mut s = sch_core::Schematic::default();
    let u = chip(&mut s, &nano, (0, 0), &[("5V", "5V"), ("4", "GND"), ("29", "GND"), ("A0", "KNOB"), ("D8", "IN1"), ("D9", "IN2"), ("D10", "IN3"), ("D11", "IN4")]);
    chip(
        &mut s,
        &library_part("ULN2003A"),
        (60, 0),
        &[("IN1", "IN1"), ("IN2", "IN2"), ("IN3", "IN3"), ("IN4", "IN4"), ("OUT1", "BLUE"), ("OUT2", "PINK"), ("OUT3", "YELLOW"), ("OUT4", "ORANGE"), ("E", "GND"), ("COM", "VM")],
    );
    chip(&mut s, &library_part("28BYJ-48"), (105, 0), &[("BLUE", "BLUE"), ("PINK", "PINK"), ("YELLOW", "YELLOW"), ("ORANGE", "ORANGE"), ("RED", "VM")]);
    two(&mut s, Kind::VSource, "5", (105, 30), ("+", "VM"), ("-", "GND"));
    two(&mut s, Kind::Capacitor, "100u", (60, 35), ("1", "VM"), ("2", "GND"));
    let vr = s.add(Kind::Pot, (0, 45), 1);
    s.components[vr].value = "10k POS=80".into();
    label_pin(&mut s, vr, "1", "5V");
    label_pin(&mut s, vr, "2", "KNOB");
    label_pin(&mut s, vr, "3", "GND");
    save(&s, "stepper_28byj48.schjson", sketch(&u, STEPPER_SKETCH, false));

    // the boost converter: the data sheet's typical application (the start is quick with a smaller output capacitor)
    let mut s = sch_core::Schematic::default();
    two(&mut s, Kind::VSource, "5", (-50, 0), ("+", "VIN"), ("-", "GND"));
    two(&mut s, Kind::Capacitor, "100u", (-50, 20), ("1", "VIN"), ("2", "GND"));
    chip(&mut s, &library_part("LM2577T-ADJ"), (0, 0), &[("VIN", "VIN"), ("COMP", "COMP"), ("SWITCH", "SW"), ("FB", "FB"), ("GND", "GND")]);
    two(&mut s, Kind::Inductor, "100u", (0, -25), ("1", "VIN"), ("2", "SW"));
    chip(&mut s, &library_part("1N5822"), (35, -10), &[("A", "SW"), ("K", "VOUT")]);
    two(&mut s, Kind::Resistor, "17.4k", (35, 10), ("1", "VOUT"), ("2", "FB"));
    two(&mut s, Kind::Resistor, "2k", (35, 25), ("1", "FB"), ("2", "GND"));
    two(&mut s, Kind::Resistor, "2.2k", (-10, 25), ("1", "COMP"), ("2", "CZ"));
    two(&mut s, Kind::Capacitor, "33n", (-10, 40), ("1", "CZ"), ("2", "GND"));
    two(&mut s, Kind::Capacitor, "220u", (70, 0), ("1", "VOUT"), ("2", "GND"));
    let load = two(&mut s, Kind::Resistor, "150", (70, 20), ("1", "VOUT"), ("2", "GND"));
    s.components[load].footprint = "R_2512".into();
    save(&s, "boost_lm2577.schjson", crate::schematic::SheetSettings { tran_stop: "15m".into(), tran_step: "1u".into(), tran_uic: true, ..Default::default() });
}

/// The sketches of the I2C sensor samples (run by avr-sim's and the live view's tests as well).
pub const WEATHER_SKETCH: &str = include_str!("../../../avr-sim/tests/firmware/weather.ino");
pub const POWER_METER_SKETCH: &str = include_str!("../../../avr-sim/tests/firmware/power_meter.ino");
pub const SERVO_BOARD_SKETCH: &str = include_str!("../../../avr-sim/tests/firmware/servo_board.ino");

/// The samples of the sensors and amplifiers of 2026-12-31: on a Nano's I2C the BME280 and the BH1750 (at 3.3 V), the INA219 measuring a load,
/// and the PCA9685 turning two servos and dimming an LED; an infrared remote's burst heard by a TSOP38238; a strain gauge's bridge read by an
/// INA128; and the LM1875 driving 8 ohm. `cargo test -p app write_sensor_and_amp_examples -- --ignored`
#[test]
#[ignore]
fn write_sensor_and_amp_examples() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
    let chip = |s: &mut sch_core::Schematic, name: &str, at: (i32, i32), pins: &[(&str, &str)]| {
        let family = part_lib::fitfam::bundled_parts().iter().find(|p| p.name == name).cloned();
        let p = family.unwrap_or_else(|| library_part(name));
        let u = s.add_custom(p.symbol(), &p.default_value(), &p.footprint_name(), at, 0);
        for q in &p.pins {
            match pins.iter().find(|(n, _)| *n == q.name || *n == q.number) {
                Some((_, net)) => label_ic(s, u, &q.number, net),
                // left open on purpose
                None => s.no_connects.push((s.components[u].refdes.clone(), q.number.clone())),
            }
        }
        s.components[u].refdes.clone()
    };
    let two = |s: &mut sch_core::Schematic, kind: Kind, value: &str, at: (i32, i32), a: (&str, &str), b: (&str, &str)| {
        let c = s.add(kind, at, 0);
        if !value.is_empty() {
            s.components[c].value = value.into();
        }
        label_pin(s, c, a.0, a.1);
        label_pin(s, c, b.0, b.1);
        c
    };
    let r = |s: &mut sch_core::Schematic, value: &str, at: (i32, i32), a: &str, b: &str| two(s, Kind::Resistor, value, at, ("1", a), ("2", b));
    let c = |s: &mut sch_core::Schematic, value: &str, at: (i32, i32), a: &str, b: &str| two(s, Kind::Capacitor, value, at, ("1", a), ("2", b));
    let v = |s: &mut sch_core::Schematic, value: &str, at: (i32, i32), a: &str, b: &str| two(s, Kind::VSource, value, at, ("+", a), ("-", b));
    let save = |s: &sch_core::Schematic, name: &str, settings: crate::schematic::SheetSettings| {
        let mut v = serde_json::to_value(s).unwrap();
        crate::schematic::with_settings(&mut v, &settings);
        std::fs::write(root.join(name), serde_json::to_string_pretty(&v).unwrap()).unwrap();
    };
    let real = |u: &str, text: &str| crate::schematic::SheetSettings {
        sketches: [(u.to_string(), text.to_string())].into_iter().collect(),
        sketch_real: [u.to_string()].into_iter().collect(),
        ..Default::default()
    };

    // the weather: both sensors on the Nano's 3.3 V
    let mut s = sch_core::Schematic::default();
    let u = chip(&mut s, "ARDUINO_NANO", (0, 0), &[("3V3", "3V3"), ("4", "GND"), ("29", "GND"), ("A4", "SDA"), ("A5", "SCL")]);
    chip(&mut s, "BME280", (65, -10), &[("VDD", "3V3"), ("VDDIO", "3V3"), ("GND", "GND"), ("SCL", "SCL"), ("SDA", "SDA"), ("SDO", "GND"), ("CSB", "3V3")]);
    chip(&mut s, "BH1750FVI-TR", (65, 25), &[("VCC", "3V3"), ("GND", "GND"), ("SCL", "SCL"), ("SDA", "SDA"), ("ADDR", "GND"), ("DVI", "DVI"), ("LUX", "LUX")]);
    let light = v(&mut s, "0.3", (105, 25), "LUX", "GND");
    s.components[light].sim_only = true;
    r(&mut s, "1k", (105, 0), "3V3", "DVI");
    c(&mut s, "1u", (105, 10), "DVI", "GND");
    r(&mut s, "4.7k", (0, 40), "3V3", "SDA");
    r(&mut s, "4.7k", (0, 50), "3V3", "SCL");
    c(&mut s, "100n", (65, 45), "3V3", "GND");
    c(&mut s, "100n", (65, 55), "3V3", "GND");
    save(&s, "weather_bme280.schjson", real(&u, WEATHER_SKETCH));

    // the power meter: a bench supply through 0.1 ohm into a load
    let mut s = sch_core::Schematic::default();
    let u = chip(&mut s, "ARDUINO_NANO", (0, 0), &[("5V", "5V"), ("4", "GND"), ("29", "GND"), ("A4", "SDA"), ("A5", "SCL")]);
    chip(&mut s, "INA219AIDR", (65, 0), &[("VS", "5V"), ("GND", "GND"), ("SCL", "SCL"), ("SDA", "SDA"), ("A0", "GND"), ("A1", "GND"), ("IN+", "SUP"), ("IN-", "LOAD")]);
    v(&mut s, "12", (105, 0), "SUP", "GND");
    let shunt = r(&mut s, "0.1", (105, 20), "SUP", "LOAD");
    let load = r(&mut s, "220", (105, 30), "LOAD", "GND");
    s.components[shunt].footprint = "R_2512".into();
    s.components[load].footprint = "R_2512".into();
    r(&mut s, "4.7k", (0, 40), "5V", "SDA");
    r(&mut s, "4.7k", (0, 50), "5V", "SCL");
    c(&mut s, "100n", (65, 40), "5V", "GND");
    save(&s, "power_meter_ina219.schjson", real(&u, POWER_METER_SKETCH));

    // the servo board
    let mut s = sch_core::Schematic::default();
    let u = chip(&mut s, "ARDUINO_NANO", (0, 0), &[("5V", "5V"), ("4", "GND"), ("29", "GND"), ("A4", "SDA"), ("A5", "SCL")]);
    let mut pins = vec![("VDD", "5V"), ("VSS", "GND"), ("SCL", "SCL"), ("SDA", "SDA"), ("OE", "GND"), ("EXTCLK", "GND"), ("LED0", "SIG0"), ("LED1", "SIG1"), ("LED15", "LIGHT")];
    pins.extend(["A0", "A1", "A2", "A3", "A4", "A5"].map(|a| (a, "GND")));
    chip(&mut s, "PCA9685PW", (65, 0), &pins);
    chip(&mut s, "MICRO_SERVO", (115, -20), &[("1", "GND"), ("2", "VM"), ("3", "SIG0")]);
    chip(&mut s, "MICRO_SERVO", (115, 5), &[("1", "GND"), ("2", "VM"), ("3", "SIG1")]);
    v(&mut s, "5", (145, -10), "VM", "GND");
    let bulk = c(&mut s, "470u", (145, 10), "VM", "GND");
    s.components[bulk].footprint = "CP_Radial_D10.0mm_P5.00mm".into();
    r(&mut s, "330", (110, 30), "LIGHT", "LEDA");
    two(&mut s, Kind::Led, "", (135, 30), ("A", "LEDA"), ("K", "GND"));
    r(&mut s, "4.7k", (0, 40), "5V", "SDA");
    r(&mut s, "4.7k", (0, 50), "5V", "SCL");
    c(&mut s, "100n", (65, 45), "5V", "GND");
    save(&s, "servo_board_pca9685.schjson", real(&u, SERVO_BOARD_SKETCH));

    // the remote control: 38 kHz and the code in two transistors one above the other; RS turns the LED's 100 mA into its light four metres off (40 mW/sr at least)
    let mut s = sch_core::Schematic::default();
    v(&mut s, "5", (-40, 0), "5V", "GND");
    v(&mut s, "PULSE(0 5 0 0.2u 0.2u 8.5u 26.316u)", (-40, 20), "CARRIER", "GND");
    v(&mut s, "PULSE(0 5 0.5m 1u 1u 0.6m 1.2m)", (-40, 40), "CODE", "GND");
    let rl = r(&mut s, "39", (0, -20), "5V", "LA");
    s.components[rl].footprint = "R_1206".into();
    chip(&mut s, "TSAL6200", (25, -20), &[("A", "LA"), ("K", "LK")]);
    r(&mut s, "1k", (0, 0), "CARRIER", "B1");
    chip(&mut s, "PN2222A", (25, 0), &[("B", "B1"), ("C", "LK"), ("E", "MID")]);
    r(&mut s, "1k", (0, 20), "CODE", "B2");
    chip(&mut s, "PN2222A", (25, 20), &[("B", "B2"), ("C", "MID"), ("E", "IR")]);
    let rs = r(&mut s, "0.025", (25, 40), "IR", "GND");
    s.components[rs].sim_only = true;
    chip(&mut s, "TSOP38238", (70, 0), &[("VS", "5V"), ("GND", "GND"), ("OUT", "OUT"), ("IR", "IR")]);
    c(&mut s, "100n", (70, 25), "5V", "GND");
    save(&s, "ir_remote_tsop38238.schjson", crate::schematic::SheetSettings { tran_stop: "4m".into(), tran_step: "1u".into(), ..Default::default() });

    // the strain gauge
    let mut s = sch_core::Schematic::default();
    v(&mut s, "5", (-60, 0), "VCC", "GND");
    v(&mut s, "5", (-60, 20), "GND", "VEE");
    r(&mut s, "350", (-20, -10), "VCC", "SP");
    r(&mut s, "350", (-20, 10), "SP", "GND");
    r(&mut s, "350", (5, -10), "VCC", "SN");
    r(&mut s, "349.3", (5, 10), "SN", "GND");
    chip(&mut s, "INA128P", (45, 0), &[("IN+", "SP"), ("IN-", "SN"), ("RG1", "RGA"), ("RG2", "RGB"), ("OUT", "OUT"), ("REF", "GND"), ("V+", "VCC"), ("V-", "VEE")]);
    r(&mut s, "499", (45, -25), "RGA", "RGB");
    r(&mut s, "10k", (80, 0), "OUT", "GND");
    c(&mut s, "100n", (45, 30), "VCC", "GND");
    c(&mut s, "100n", (45, 40), "VEE", "GND");
    save(&s, "strain_gauge_ina128.schjson", Default::default());

    // the 20 W amplifier: the data sheet's circuit
    let mut s = sch_core::Schematic::default();
    v(&mut s, "25", (-60, -10), "VCC", "GND");
    v(&mut s, "25", (-60, 10), "GND", "VEE");
    v(&mut s, "SIN(0 0.8 1k)", (-60, 30), "IN", "GND");
    c(&mut s, "2.2u", (-25, 0), "IN", "INP");
    r(&mut s, "22k", (-25, 15), "INP", "GND");
    chip(&mut s, "LM1875T", (15, 0), &[("IN+", "INP"), ("IN-", "FB"), ("OUT", "OUT"), ("V+", "VCC"), ("V-", "VEE")]);
    // on a heat sink of 2 deg C/W (3 deg C/W inside)
    let amp = s.components.iter_mut().rfind(|c| c.refdes == "U1").unwrap();
    amp.heatsink = 2.0;
    r(&mut s, "20k", (15, -25), "OUT", "FB");
    r(&mut s, "1k", (15, 25), "FB", "FBC");
    let low = c(&mut s, "22u", (15, 35), "FBC", "GND");
    s.components[low].footprint = "CP_Radial_D5.0mm_P2.00mm".into();
    r(&mut s, "1", (50, -10), "OUT", "ZOB");
    let zobel = c(&mut s, "220n", (50, 5), "ZOB", "GND");
    s.components[zobel].footprint = "C_1206".into();
    let speaker = r(&mut s, "8", (75, 0), "OUT", "GND");
    s.components[speaker].footprint = "TerminalBlock_1x02_P5.08mm".into();
    for (k, rail) in ["VCC", "VEE"].into_iter().enumerate() {
        let small = c(&mut s, "100n", (50 + 25 * k as i32, 25), rail, "GND");
        s.components[small].footprint = "C_1206".into();
        let big = c(&mut s, "100u", (50 + 25 * k as i32, 35), rail, "GND");
        s.components[big].footprint = "CP_Radial_D10.0mm_P5.00mm".into();
    }
    save(&s, "audio_lm1875.schjson", crate::schematic::SheetSettings { tran_stop: "20m".into(), tran_step: "5u".into(), ..Default::default() });
}

/// The sketches of the samples whose parts speak on the chip's own pins (run by the live view's tests as well).
pub const THERMOMETER_SKETCH: &str = include_str!("../../../avr-sim/tests/firmware/thermometer.ino");
pub const DISTANCE_SKETCH: &str = include_str!("../../../avr-sim/tests/firmware/distance_light.ino");
pub const SCALE_SKETCH: &str = include_str!("../../../avr-sim/tests/firmware/scale.ino");
pub const SPI_LOGGER_SKETCH: &str = include_str!("../../../avr-sim/tests/firmware/spi_logger.ino");

/// The samples of the parts on the Nano's own pins (avr-sim's c/pin_parts.c): a DS18B20's temperature on four digits behind a MAX7219, an
/// HC-SR04's distance as the light of four WS2812B, a load cell read by an HX711, and an MCP3008, a 25LC256 and a DHT22 together.
/// `cargo test -p app write_pin_part_examples -- --ignored`
#[test]
#[ignore]
fn write_pin_part_examples() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
    let chip = |s: &mut sch_core::Schematic, name: &str, at: (i32, i32), pins: &[(&str, &str)]| {
        let p = library_part(name);
        let u = s.add_custom(p.symbol(), &p.default_value(), &p.footprint_name(), at, 0);
        for q in &p.pins {
            match pins.iter().find(|(n, _)| *n == q.name || *n == q.number) {
                Some((_, net)) => label_ic(s, u, &q.number, net),
                // left open on purpose
                None => s.no_connects.push((s.components[u].refdes.clone(), q.number.clone())),
            }
        }
        s.components[u].refdes.clone()
    };
    let two = |s: &mut sch_core::Schematic, kind: Kind, value: &str, at: (i32, i32), a: (&str, &str), b: (&str, &str)| {
        let c = s.add(kind, at, 0);
        s.components[c].value = value.into();
        label_pin(s, c, a.0, a.1);
        label_pin(s, c, b.0, b.1);
        c
    };
    let r = |s: &mut sch_core::Schematic, value: &str, at: (i32, i32), a: &str, b: &str| two(s, Kind::Resistor, value, at, ("1", a), ("2", b));
    let c = |s: &mut sch_core::Schematic, value: &str, at: (i32, i32), a: &str, b: &str| two(s, Kind::Capacitor, value, at, ("1", a), ("2", b));
    let v = |s: &mut sch_core::Schematic, value: &str, at: (i32, i32), a: &str, b: &str| two(s, Kind::VSource, value, at, ("+", a), ("-", b));
    let save = |s: &sch_core::Schematic, name: &str, u: &str, text: &str| {
        let mut v = serde_json::to_value(s).unwrap();
        let settings = crate::schematic::SheetSettings {
            sketches: [(u.to_string(), text.to_string())].into_iter().collect(),
            sketch_real: [u.to_string()].into_iter().collect(),
            ..Default::default()
        };
        crate::schematic::with_settings(&mut v, &settings);
        std::fs::write(root.join(name), serde_json::to_string_pretty(&v).unwrap()).unwrap();
    };
    let nano = [("5V", "5V"), ("4", "GND"), ("29", "GND")];

    // the thermometer
    let mut s = sch_core::Schematic::default();
    let u = chip(&mut s, "ARDUINO_NANO", (0, 0), &[&nano[..], &[("D2", "DQ"), ("D10", "LOAD"), ("D11", "DIN"), ("D13", "CLK")]].concat());
    chip(&mut s, "DS18B20", (0, 45), &[("DQ", "DQ"), ("VDD", "5V"), ("GND", "GND")]);
    let segs = ["A", "B", "C", "D", "E", "F", "G", "DP"].map(|x| (format!("SEG{x}"), format!("S{x}")));
    let mut pins = vec![("DIN", "DIN"), ("CLK", "CLK"), ("LOAD", "LOAD"), ("ISET", "ISET"), ("V+", "5V"), ("GND", "GND"), ("DIG0", "K1"), ("DIG1", "K2"), ("DIG2", "K3"), ("DIG3", "K4")];
    pins.extend(segs.iter().map(|(a, b)| (a.as_str(), b.as_str())));
    chip(&mut s, "MAX7219CNG", (65, 0), &pins);
    // the right-hand digit is the first
    let mut pins = vec![("DIG4", "K1"), ("DIG3", "K2"), ("DIG2", "K3"), ("DIG1", "K4")];
    pins.extend(["a", "b", "c", "d", "e", "f", "g", "dp"].into_iter().zip(segs.iter().map(|(_, b)| b.as_str())));
    chip(&mut s, "CC56-12SRWA", (120, 0), &pins);
    r(&mut s, "30k", (65, 50), "5V", "ISET");
    r(&mut s, "4.7k", (0, 65), "5V", "DQ");
    c(&mut s, "100n", (65, 60), "5V", "GND");
    let big = c(&mut s, "10u", (65, 70), "5V", "GND");
    s.components[big].footprint = "CP_Radial_D5_P2.0".into();
    save(&s, "thermometer_max7219.schjson", &u, THERMOMETER_SKETCH);

    // the distance light
    let mut s = sch_core::Schematic::default();
    let u = chip(&mut s, "ARDUINO_NANO", (0, 0), &[&nano[..], &[("D3", "TRIG"), ("D4", "ECHO"), ("D6", "DATA")]].concat());
    chip(&mut s, "HC-SR04", (60, -15), &[("VCC", "5V"), ("GND", "GND"), ("TRIG", "TRIG"), ("ECHO", "ECHO"), ("DIST", "DIST")]);
    let far = v(&mut s, "0.8", (95, -15), "DIST", "GND");
    s.components[far].sim_only = true;
    r(&mut s, "330", (45, 15), "DATA", "L0");
    for k in 0..4 {
        let (din, dout) = (format!("L{k}"), format!("L{}", k + 1));
        let mut pins = vec![("VDD", "5V"), ("VSS", "GND"), ("DIN", din.as_str())];
        if k < 3 {
            pins.push(("DOUT", &dout));
        }
        chip(&mut s, "WS2812B", (30 + 30 * k, 40), &pins);
        c(&mut s, "100n", (30 + 30 * k, 60), "5V", "GND");
    }
    save(&s, "distance_ws2812b.schjson", &u, DISTANCE_SKETCH);

    // the scale: a load cell's bridge of 350 ohm; V1 is the load (1 V a kilogram), as the bridge's own small voltage
    let mut s = sch_core::Schematic::default();
    let u = chip(&mut s, "ARDUINO_NANO", (0, 0), &[&nano[..], &[("D2", "SCK"), ("D3", "DOUT")]].concat());
    chip(
        &mut s,
        "HX711",
        (60, 0),
        &[("PD_SCK", "SCK"), ("DOUT", "DOUT"), ("INA+", "SP"), ("INA-", "SN"), ("INB+", "GND"), ("INB-", "GND"), ("VSUP", "5V"), ("AVDD", "5V"), ("DVDD", "5V"), ("AGND", "GND"), ("VFB", "GND"), ("VBG", "VBG"), ("RATE", "GND"), ("XI", "GND")],
    );
    c(&mut s, "100n", (60, 40), "VBG", "GND");
    c(&mut s, "100n", (60, 50), "5V", "GND");
    let big = c(&mut s, "10u", (60, 60), "5V", "GND");
    s.components[big].footprint = "CP_Radial_D5_P2.0".into();
    r(&mut s, "350", (110, -20), "5V", "SP");
    r(&mut s, "350", (110, -5), "SP", "GND");
    r(&mut s, "350", (110, 10), "5V", "SN");
    r(&mut s, "350", (110, 25), "SN", "GND");
    let load = v(&mut s, "0.3", (150, 0), "LOAD", "GND");
    let push = r(&mut s, "175k", (150, 25), "LOAD", "SP");
    s.components[load].sim_only = true;
    s.components[push].sim_only = true;
    save(&s, "scale_hx711.schjson", &u, SCALE_SKETCH);

    // three on their wires
    let mut s = sch_core::Schematic::default();
    let u = chip(&mut s, "ARDUINO_NANO", (0, 0), &[&nano[..], &[("D2", "DATA"), ("D9", "CSM"), ("D10", "CSA"), ("D11", "MOSI"), ("D12", "MISO"), ("D13", "SCK")]].concat());
    let mut pins = vec![("VDD", "5V"), ("VREF", "5V"), ("AGND", "GND"), ("DGND", "GND"), ("CS/SHDN", "CSA"), ("CLK", "SCK"), ("DIN", "MOSI"), ("DOUT", "MISO"), ("CH0", "KNOB")];
    pins.extend(["CH1", "CH2", "CH3", "CH4", "CH5", "CH6", "CH7"].map(|n| (n, "GND")));
    chip(&mut s, "MCP3008-I/P", (60, 0), &pins);
    chip(&mut s, "25LC256-I/P", (60, 45), &[("VCC", "5V"), ("VSS", "GND"), ("CS", "CSM"), ("SCK", "SCK"), ("SI", "MOSI"), ("SO", "MISO"), ("WP", "5V"), ("HOLD", "5V")]);
    chip(&mut s, "DHT22 (AM2303)", (0, 45), &[("VDD", "5V"), ("GND", "GND"), ("DATA", "DATA")]);
    r(&mut s, "10k", (0, 65), "5V", "DATA");
    let vr = s.add(Kind::Pot, (105, 0), 1);
    s.components[vr].value = "10k POS=30".into();
    label_pin(&mut s, vr, "1", "5V");
    label_pin(&mut s, vr, "2", "KNOB");
    label_pin(&mut s, vr, "3", "GND");
    c(&mut s, "100n", (105, 40), "5V", "GND");
    c(&mut s, "1u", (105, 50), "5V", "GND");
    save(&s, "spi_logger_mcp3008.schjson", &u, SPI_LOGGER_SKETCH);
}

/// The sketch of the DAC and ADC sample (avr-sim's tests/firmware/dac_adc.ino).
pub const DAC_ADC_SKETCH: &str = include_str!("../../../avr-sim/tests/firmware/dac_adc.ino");

/// Samples of the classic ICs added on 2026-12-31: a counter that drives a digit by itself (CD4026B), a bar of LEDs that measures a battery
/// (LM3914), a fast pulse through two couplers (PC817 and 6N137), and a DAC read back by an ADC (MCP4921 and MCP3208 on a Nano).
/// `cargo test -p app write_counter_and_meter_examples -- --ignored`
#[test]
#[ignore]
fn write_counter_and_meter_examples() {
    use crate::schematic::SheetSettings;
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
    let chip = |s: &mut sch_core::Schematic, name: &str, at: (i32, i32), pins: &[(&str, &str)]| {
        let p = library_part(name);
        let u = s.add_custom(p.symbol(), &p.default_value(), &p.footprint_name(), at, 0);
        for q in &p.pins {
            match pins.iter().find(|(n, _)| *n == q.name || *n == q.number) {
                Some((_, net)) => label_ic(s, u, &q.number, net),
                // left open on purpose
                None => s.no_connects.push((s.components[u].refdes.clone(), q.number.clone())),
            }
        }
        s.components[u].refdes.clone()
    };
    let two = |s: &mut sch_core::Schematic, kind: Kind, value: &str, at: (i32, i32), a: (&str, &str), b: (&str, &str)| {
        let c = s.add(kind, at, 0);
        if !value.is_empty() {
            s.components[c].value = value.into();
        }
        label_pin(s, c, a.0, a.1);
        label_pin(s, c, b.0, b.1);
    };
    let r = |s: &mut sch_core::Schematic, value: &str, at: (i32, i32), a: &str, b: &str| two(s, Kind::Resistor, value, at, ("1", a), ("2", b));
    let c = |s: &mut sch_core::Schematic, value: &str, at: (i32, i32), a: &str, b: &str| two(s, Kind::Capacitor, value, at, ("1", a), ("2", b));
    let v = |s: &mut sch_core::Schematic, value: &str, at: (i32, i32), a: &str, b: &str| two(s, Kind::VSource, value, at, ("+", a), ("-", b));
    let save = |s: &sch_core::Schematic, name: &str, settings: SheetSettings| {
        let mut v = serde_json::to_value(s).unwrap();
        crate::schematic::with_settings(&mut v, &settings);
        std::fs::write(root.join(name), serde_json::to_string_pretty(&v).unwrap()).unwrap();
    };
    let tran = |stop: &str, step: &str| SheetSettings { tran_stop: stop.into(), tran_step: step.into(), ..Default::default() };

    // the counter: about 10 Hz, a digit without a decoder
    let mut s = sch_core::Schematic::default();
    v(&mut s, "9", (-50, 0), "9V", "GND");
    chip(&mut s, "LMC555", (-10, 0), &[("8", "9V"), ("4", "9V"), ("1", "GND"), ("5", "CONT"), ("7", "DIS"), ("6", "CAP"), ("2", "CAP"), ("3", "CLK")]);
    r(&mut s, "10k", (-15, 30), "9V", "DIS");
    r(&mut s, "68k", (15, 30), "DIS", "CAP");
    c(&mut s, "1u", (-15, 45), "CAP", "GND");
    c(&mut s, "10n", (15, 45), "CONT", "GND");
    let segs = ["a", "b", "c", "d", "e", "f", "g"];
    let (from, to) = (segs.map(|x| format!("Q{x}")), segs.map(|x| format!("S{x}")));
    let mut pins = vec![("CLOCK", "CLK"), ("INH", "GND"), ("RESET", "RST"), ("DEI", "9V"), ("CO", "CARRY"), ("VDD", "9V"), ("VSS", "GND")];
    pins.extend(segs.iter().zip(&from).map(|(a, b)| (*a, b.as_str())));
    chip(&mut s, "CD4026B", (45, 0), &pins);
    c(&mut s, "100n", (45, 40), "9V", "RST");
    r(&mut s, "100k", (45, 55), "RST", "GND");
    for (k, (a, b)) in from.iter().zip(&to).enumerate() {
        r(&mut s, "1k", (85, -25 + 9 * k as i32), a, b);
    }
    let mut pins = vec![("COM", "GND")];
    pins.extend(segs.iter().zip(&to).map(|(a, b)| (*a, b.as_str())));
    chip(&mut s, "SEG7_CC_0.56", (120, 0), &pins);
    save(&s, "counter_4026.schjson", tran("1.6", "0.5m"));

    // the battery's meter: 10 to 15 V as 0.64 to 0.96 V, the bar's ten steps between half and all of the reference's 1.28 V
    let mut s = sch_core::Schematic::default();
    v(&mut s, "PWL(0 9 1 15)", (-55, 0), "BAT", "GND");
    v(&mut s, "5", (-55, 30), "5V", "GND");
    r(&mut s, "100k", (-25, -10), "BAT", "SIG");
    r(&mut s, "9.31k", (-25, 5), "SIG", "GND");
    r(&mut s, "1.2k", (-25, 25), "REF", "GND");
    chip(&mut s, "LM3914N-1", (15, 0), &[("SIG", "SIG"), ("RHI", "REF"), ("RLO", "GND"), ("REFOUT", "REF"), ("REFADJ", "GND"), ("MODE", "5V"), ("V+", "5V"), ("V-", "GND")]
        .into_iter()
        .chain([("LED1", "L1"), ("LED2", "L2"), ("LED3", "L3"), ("LED4", "L4"), ("LED5", "L5"), ("LED6", "L6"), ("LED7", "L7"), ("LED8", "L8"), ("LED9", "L9"), ("LED10", "L10")])
        .collect::<Vec<_>>());
    c(&mut s, "2.2u", (-25, 40), "5V", "GND");
    for k in 0..10 {
        two(&mut s, Kind::Led, "", (55, -45 + 10 * k), ("A", "5V"), ("K", &format!("L{}", 10 - k)));
    }
    save(&s, "battery_bar_lm3914.schjson", tran("1", "1m"));

    // two couplers and one pulse train of 500 kHz
    let mut s = sch_core::Schematic::default();
    v(&mut s, "PULSE(0 5 1u 5n 5n 1u 2u)", (-55, 0), "IN", "GND");
    v(&mut s, "5", (90, 0), "5V", "GND2");
    r(&mut s, "330", (-25, -15), "IN", "A1");
    chip(&mut s, "PC817", (10, -15), &[("A", "A1"), ("K", "GND"), ("C", "SLOW"), ("E", "GND2")]);
    r(&mut s, "1k", (45, -15), "5V", "SLOW");
    r(&mut s, "330", (-25, 20), "IN", "A2");
    chip(&mut s, "6N137M", (10, 20), &[("A", "A2"), ("K", "GND"), ("VO", "FAST"), ("VCC", "5V"), ("GND", "GND2")]);
    r(&mut s, "1k", (45, 10), "5V", "FAST");
    c(&mut s, "100n", (45, 25), "5V", "GND2");
    r(&mut s, "10Meg", (-25, 40), "GND2", "GND");
    save(&s, "fast_coupler_6n137.schjson", tran("10u", "10n"));

    // the DAC and the ADC on the same three wires
    let mut s = sch_core::Schematic::default();
    let u = chip(&mut s, "ARDUINO_NANO", (0, 0), &[("5V", "5V"), ("4", "GND"), ("29", "GND"), ("D9", "CSD"), ("D10", "CSA"), ("D11", "MOSI"), ("D12", "MISO"), ("D13", "SCK")]);
    chip(&mut s, "MCP4921-E/P", (60, -20), &[("VDD", "5V"), ("AVSS", "GND"), ("CS", "CSD"), ("SCK", "SCK"), ("SDI", "MOSI"), ("LDAC", "GND"), ("VREFA", "5V"), ("VOUTA", "DAC")]);
    let mut pins = vec![("VDD", "5V"), ("VREF", "5V"), ("AGND", "GND"), ("DGND", "GND"), ("CS/SHDN", "CSA"), ("CLK", "SCK"), ("DIN", "MOSI"), ("DOUT", "MISO"), ("CH0", "OUT")];
    pins.extend(["CH1", "CH2", "CH3", "CH4", "CH5", "CH6", "CH7"].map(|n| (n, "GND")));
    chip(&mut s, "MCP3208-CI/P", (60, 25), &pins);
    r(&mut s, "1k", (100, -20), "DAC", "OUT");
    c(&mut s, "100n", (100, -5), "OUT", "GND");
    c(&mut s, "100n", (100, 15), "5V", "GND");
    c(&mut s, "1u", (100, 30), "5V", "GND");
    let settings = SheetSettings { sketches: [(u.clone(), DAC_ADC_SKETCH.to_string())].into_iter().collect(), sketch_real: [u].into_iter().collect(), ..Default::default() };
    save(&s, "dac_adc_mcp4921.schjson", settings);
}

/// The ATtiny85 sample (W5 ③): an ATtiny85 (DIP-8) on a 5 V bench supply, an LED on PB1 (330 ohm) blinking at the pace a
/// potentiometer on A1 (PB2) sets. `cargo test -p app write_attiny85_example -- --ignored`
#[test]
#[ignore]
fn write_attiny85_example() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
    let tiny = library_part("ATTINY85-20PU");
    let mut s = sch_core::Schematic::default();
    let v1 = s.add(Kind::VSource, (-40, 0), 0);
    s.components[v1].value = "5".into();
    label_pin(&mut s, v1, "+", "5V");
    label_pin(&mut s, v1, "-", "GND");
    let u = s.add_custom(tiny.symbol(), &tiny.default_value(), &tiny.footprint_name(), (20, 0), 0);
    // pins: 8 VCC, 4 GND, 6 PB1, 7 PB2
    label_pin(&mut s, u, "8", "5V");
    label_pin(&mut s, u, "4", "GND");
    label_pin(&mut s, u, "6", "OUT");
    label_pin(&mut s, u, "7", "KNOB");
    let r = s.add(Kind::Resistor, (60, -10), 1);
    s.components[r].value = "330".into();
    label_pin(&mut s, r, "1", "OUT");
    label_pin(&mut s, r, "2", "LEDA");
    let d = s.add(Kind::Led, (60, 10), 1);
    label_pin(&mut s, d, "A", "LEDA");
    label_pin(&mut s, d, "K", "GND");
    let vr = s.add(Kind::Pot, (-10, 30), 1);
    s.components[vr].value = "10k POS=30".into();
    label_pin(&mut s, vr, "1", "5V");
    label_pin(&mut s, vr, "2", "KNOB");
    label_pin(&mut s, vr, "3", "GND");
    let c = s.add(Kind::Capacitor, (0, -30), 1);
    s.components[c].value = "100n".into();
    label_pin(&mut s, c, "1", "5V");
    label_pin(&mut s, c, "2", "GND");
    let mut v = serde_json::to_value(&s).unwrap();
    let settings = crate::schematic::SheetSettings { sketches: [(s.components[u].refdes.clone(), ATTINY85_SKETCH.to_string())].into_iter().collect(), ..Default::default() };
    crate::schematic::with_settings(&mut v, &settings);
    std::fs::write(root.join("attiny85_blink.schjson"), serde_json::to_string_pretty(&v).unwrap()).unwrap();
}

/// The SHT31 sample (W5 ⑤): an SHT31 module on the Nano's I2C bus (SDA A4, SCL A5, powered from its 5 V; the module's own
/// pull-ups), read by the real chip's instructions; an LED on D13 (330 ohm) lit from 28 degrees.
/// `cargo test -p app write_arduino_sht31_example -- --ignored`
#[test]
#[ignore]
fn write_arduino_sht31_example() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
    let nano = library_part("ARDUINO_NANO");
    let sht = library_part("SHT31_MODULE");
    let mut s = sch_core::Schematic::default();
    let u = s.add_custom(nano.symbol(), &nano.default_value(), &nano.footprint_name(), (20, 0), 0);
    let number = |name: &str| nano.pins.iter().find(|p| p.name == name).map(|p| p.number.clone()).unwrap();
    label_pin(&mut s, u, &number("D13"), "OUT");
    label_pin(&mut s, u, "4", "GND");
    label_pin(&mut s, u, "29", "GND");
    label_pin(&mut s, u, &number("5V"), "5V");
    label_pin(&mut s, u, &number("A4"), "SDA");
    label_pin(&mut s, u, &number("A5"), "SCL");
    let r = s.add(Kind::Resistor, (60, -10), 1);
    s.components[r].value = "330".into();
    label_pin(&mut s, r, "1", "OUT");
    label_pin(&mut s, r, "2", "LEDA");
    let d = s.add(Kind::Led, (60, 10), 1);
    label_pin(&mut s, d, "A", "LEDA");
    label_pin(&mut s, d, "K", "GND");
    let m = s.add_custom(sht.symbol(), &sht.default_value(), &sht.footprint_name(), (-30, 0), 0);
    label_pin(&mut s, m, "1", "5V");
    label_pin(&mut s, m, "2", "GND");
    label_pin(&mut s, m, "3", "SCL");
    label_pin(&mut s, m, "4", "SDA");
    let mut v = serde_json::to_value(&s).unwrap();
    let refdes = s.components[u].refdes.clone();
    let settings = crate::schematic::SheetSettings {
        sketches: [(refdes.clone(), ARDUINO_SHT31_SKETCH.to_string())].into_iter().collect(),
        sketch_real: [refdes].into_iter().collect(),
        ..Default::default()
    };
    crate::schematic::with_settings(&mut v, &settings);
    std::fs::write(root.join("arduino_sht31.schjson"), serde_json::to_string_pretty(&v).unwrap()).unwrap();
}

/// The Arduino samples (B6 ⑤): an Arduino Nano blinking an LED on D13 (through 330 ohm), and one reading a potentiometer on A0 to
/// set an LED on D9. The Nano gives the 5 V from USB. `cargo test -p app write_arduino_examples -- --ignored`
#[test]
#[ignore]
fn write_arduino_examples() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
    for (file, pot) in [("arduino_blink", false), ("arduino_pot", true)] {
        let nano = library_part("ARDUINO_NANO");
        let mut s = sch_core::Schematic::default();
        let u = s.add_custom(nano.symbol(), &nano.default_value(), &nano.footprint_name(), (20, 0), 0);
        // pins: 16 D13, 12 D9, 19 A0, 27 5V, 4 and 29 GND
        let out = if pot { "12" } else { "16" };
        label_pin(&mut s, u, out, "OUT");
        label_pin(&mut s, u, "4", "GND");
        label_pin(&mut s, u, "29", "GND");
        label_pin(&mut s, u, "27", "5V");
        let r = s.add(Kind::Resistor, (60, -10), 1);
        s.components[r].value = "330".into();
        label_pin(&mut s, r, "1", "OUT");
        label_pin(&mut s, r, "2", "LEDA");
        let d = s.add(Kind::Led, (60, 10), 1);
        label_pin(&mut s, d, "A", "LEDA");
        label_pin(&mut s, d, "K", "GND");
        let sketch = if pot {
            let vr = s.add(Kind::Pot, (-20, 0), 1);
            s.components[vr].value = "10k POS=30".into();
            label_pin(&mut s, vr, "1", "5V");
            label_pin(&mut s, vr, "2", "KNOB");
            label_pin(&mut s, vr, "3", "GND");
            label_pin(&mut s, u, "19", "KNOB");
            ARDUINO_POT_SKETCH
        } else {
            // the same sketch as a folder arduino-cli builds (W4, "ピンとファーム…" → "ビルドと書き込み"); the port is the user's
            let dir = root.join("firmware/blink");
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join("blink.ino"), crate::breadboard::BLINK).unwrap();
            s.firmware = sch_core::firmware::FirmwareBuild { toolchain: "arduino".into(), folder: "firmware/blink".into(), board: "arduino:avr:nano".into(), ..Default::default() };
            crate::breadboard::BLINK
        };
        let mut v = serde_json::to_value(&s).unwrap();
        let settings = crate::schematic::SheetSettings { sketches: [(s.components[u].refdes.clone(), sketch.to_string())].into_iter().collect(), ..Default::default() };
        crate::schematic::with_settings(&mut v, &settings);
        std::fs::write(root.join(format!("{file}.schjson")), serde_json::to_string_pretty(&v).unwrap()).unwrap();
    }
}

/// The sketch of the Pico 2 sample: the LED on GP15 blinks, its pace set by the knob on A0 (GP26), and the pace goes to the serial
/// monitor.
const PICO2_BLINK_SKETCH: &str = "// Raspberry Pi Pico 2: blink the LED on GP15; the knob on A0 (GP26) sets the pace
void setup() {
  pinMode(15, OUTPUT);
  Serial.begin(115200);
}

void loop() {
  int wait = map(analogRead(A0), 0, 1023, 100, 1000);
  Serial.println(wait);
  digitalWrite(15, HIGH);
  delay(wait);
  digitalWrite(15, LOW);
  delay(wait);
}
";

/// The Raspberry Pi Pico 2 sample: an LED (330 ohm) on GP15 and a potentiometer from 3V3 on A0 (GP26); the pins are 3.3 V.
/// `cargo test -p app write_pico2_example -- --ignored`
#[test]
#[ignore]
fn write_pico2_example() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
    let pico = library_part("PICO2");
    let mut s = sch_core::Schematic::default();
    let u = s.add_custom(pico.symbol(), &pico.default_value(), &pico.footprint_name(), (20, 0), 0);
    // pins: 20 GP15, 31 GP26/A0, 36 3V3, 3 and 38 GND
    label_pin(&mut s, u, "20", "OUT");
    label_pin(&mut s, u, "3", "GND");
    label_pin(&mut s, u, "38", "GND");
    label_pin(&mut s, u, "36", "3V3");
    label_pin(&mut s, u, "31", "KNOB");
    let r = s.add(Kind::Resistor, (70, -10), 1);
    s.components[r].value = "330".into();
    label_pin(&mut s, r, "1", "OUT");
    label_pin(&mut s, r, "2", "LEDA");
    let d = s.add(Kind::Led, (70, 10), 1);
    label_pin(&mut s, d, "A", "LEDA");
    label_pin(&mut s, d, "K", "GND");
    let vr = s.add(Kind::Pot, (-30, 0), 1);
    s.components[vr].value = "10k POS=30".into();
    label_pin(&mut s, vr, "1", "3V3");
    label_pin(&mut s, vr, "2", "KNOB");
    label_pin(&mut s, vr, "3", "GND");
    let mut v = serde_json::to_value(&s).unwrap();
    let settings = crate::schematic::SheetSettings { sketches: [(s.components[u].refdes.clone(), PICO2_BLINK_SKETCH.to_string())].into_iter().collect(), ..Default::default() };
    crate::schematic::with_settings(&mut v, &settings);
    std::fs::write(root.join("pico2_blink.schjson"), serde_json::to_string_pretty(&v).unwrap()).unwrap();
}

/// The blocks of the Arduino blocks sample: the button on D2 (to ground, the pin pulled up inside) lights the LED on D13 while it
/// is held, and each press is counted and sent to the serial monitor.
fn arduino_blocks_sketch() -> String {
    use sim_core::sketch::blocks::{BExpr, Block, BlockSketch, PinMode, VarDecl};
    let pressed = || BExpr::Bin("==".into(), Box::new(BExpr::DigitalRead(Box::new(BExpr::Int(2)))), Box::new(BExpr::Name("LOW".into())));
    let led = || BExpr::Name("LED_BUILTIN".into());
    let s = BlockSketch {
        vars: vec![VarDecl { name: "presses".into(), float: false, init: BExpr::Int(0) }],
        setup: vec![
            Block::PinMode { pin: led(), mode: PinMode::Output },
            Block::PinMode { pin: BExpr::Int(2), mode: PinMode::InputPullup },
            Block::SerialBegin(BExpr::Int(9600)),
        ],
        looped: vec![
            Block::If {
                cond: pressed(),
                then: vec![
                    Block::DigitalWrite { pin: led(), value: BExpr::Name("HIGH".into()) },
                    Block::Change { name: "presses".into(), by: BExpr::Int(1) },
                    Block::Print { value: BExpr::Text("presses: ".into()), newline: false },
                    Block::Print { value: BExpr::Name("presses".into()), newline: true },
                    // wait for the button to be let go (one press is counted once)
                    Block::While { cond: pressed(), body: vec![Block::Delay(BExpr::Int(10))] },
                ],
                els: Some(vec![Block::DigitalWrite { pin: led(), value: BExpr::Name("LOW".into()) }]),
            },
            Block::Delay(BExpr::Int(20)),
        ],
    };
    // without the "made from blocks" comment line: the sample reads the same in either language (the app writes that line,
    // in the UI's language, when the blocks are first changed)
    let code = sim_core::sketch::blocks::to_code(&s);
    code.strip_prefix(sim_core::sketch::blocks::HEADER).unwrap_or(&code).trim_start_matches('\n').to_string()
}

/// The Arduino blocks sample (B6): an Arduino Nano with a push button from D2 to ground and an LED (330 ohm) on D13, its sketch
/// written as blocks. `cargo test -p app write_arduino_blocks_example -- --ignored`
#[test]
#[ignore]
fn write_arduino_blocks_example() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
    let nano = library_part("ARDUINO_NANO");
    let mut s = sch_core::Schematic::default();
    let u = s.add_custom(nano.symbol(), &nano.default_value(), &nano.footprint_name(), (20, 0), 0);
    // pins: 5 D2, 16 D13, 4 and 29 GND (named sideways: D2 is near the top, where a label going up would cross its neighbours)
    side_label(&mut s, u, "5", "BTN");
    side_label(&mut s, u, "16", "OUT");
    side_label(&mut s, u, "4", "GND");
    side_label(&mut s, u, "29", "GND");
    let sw_part = library_part("SW_PUSH");
    let sw = s.add_custom(sw_part.symbol(), &sw_part.default_value(), &sw_part.footprint_name(), (-30, 20), 0);
    label_pin(&mut s, sw, "1", "BTN");
    label_pin(&mut s, sw, "2", "GND");
    let r = s.add(Kind::Resistor, (60, -10), 1);
    s.components[r].value = "330".into();
    label_pin(&mut s, r, "1", "OUT");
    label_pin(&mut s, r, "2", "LEDA");
    let d = s.add(Kind::Led, (60, 10), 1);
    label_pin(&mut s, d, "A", "LEDA");
    label_pin(&mut s, d, "K", "GND");
    let mut v = serde_json::to_value(&s).unwrap();
    let refdes = s.components[u].refdes.clone();
    let settings = crate::schematic::SheetSettings {
        sketches: [(refdes.clone(), arduino_blocks_sketch())].into_iter().collect(),
        sketch_blocks: [refdes].into_iter().collect(),
        ..Default::default()
    };
    crate::schematic::with_settings(&mut v, &settings);
    std::fs::write(root.join("arduino_blocks.schjson"), serde_json::to_string_pretty(&v).unwrap()).unwrap();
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
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
    std::fs::write(root.join("audio_filter.schjson"), serde_json::to_string_pretty(&audio_filter_schematic()).unwrap()).unwrap();
}

#[test]
fn audio_filter_sample_is_what_the_generator_makes() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
    let file: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(root.join("audio_filter.schjson")).unwrap()).unwrap();
    assert_eq!(file, audio_filter_schematic(), "regenerate with write_audio_filter_example");
}

/// Generates docs/examples/pot_dimmer.schjson: a potentiometer (VR1 10k, ends on 5 V and GND, knob at 30 %) sets the base of an
/// emitter follower (Q1) that drives a LED through R1 150 ohm. The wiper only feeds the base current (under 0.1 mA), so the pot
/// stays a divider; turning it moves the LED's current from 0 to about 16 mA: `cargo test -p app write_pot_dimmer_example -- --ignored`
#[test]
#[ignore]
fn write_pot_dimmer_example() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
    let mut s = sch_core::Schematic::default();
    let v1 = s.add(Kind::VSource, (0, 0), 0);
    s.components[v1].value = "5".into();
    label(&mut s, v1, "+", "VCC");
    label(&mut s, v1, "-", "GND");
    let vr = s.add(Kind::Pot, (12, 0), 1);
    s.components[vr].value = "10k POS=30".into();
    label(&mut s, vr, "1", "VCC");
    label(&mut s, vr, "2", "W");
    label(&mut s, vr, "3", "GND");
    let q1 = s.add(Kind::Npn, (24, 0), 0);
    label(&mut s, q1, "B", "W");
    label(&mut s, q1, "C", "VCC");
    label(&mut s, q1, "E", "E");
    let r1 = s.add(Kind::Resistor, (32, 4), 1);
    s.components[r1].value = "150".into();
    label(&mut s, r1, "1", "E");
    label(&mut s, r1, "2", "LED");
    let d1 = s.add(Kind::Led, (32, 12), 1);
    label(&mut s, d1, "A", "LED");
    label(&mut s, d1, "K", "GND");
    std::fs::write(root.join("pot_dimmer.schjson"), serde_json::to_string_pretty(&s).unwrap()).unwrap();
}

/// Generates docs/examples/buzzer_button.schjson (the buzzer's sound on the breadboard, B6 ②): a push button SW1 from 5 V to the
/// buzzer BZ1's + (net S), its − on ground: `cargo test -p app write_buzzer_button_example -- --ignored`
#[test]
#[ignore]
fn write_buzzer_button_example() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
    let (mut s, place) = live_base();
    let sw = place(&mut s, "SW_PUSH", (20, 0));
    side_label(&mut s, sw, "1", "VCC");
    side_label(&mut s, sw, "2", "S");
    let bz = place(&mut s, "BUZZER_5V", (40, 4));
    side_label(&mut s, bz, "1", "S");
    side_label(&mut s, bz, "2", "GND");
    std::fs::write(root.join("buzzer_button.schjson"), serde_json::to_string_pretty(&s).unwrap()).unwrap();
}

/// Generates docs/examples/half_bridge_shoot_through.schjson: 48 V through 0.3 ohm (R1) to a 100 uF bus (C1) and a half bridge of two
/// IRF540N (Q1 high side, Q2 low side) driving a 10 ohm load (R4) at 10 kHz. The gate drives are 12 V pulses through 10 ohm (R2, R3):
/// V2 between the high gate and the switch node from 0 to 50 us, V3 on the low gate from 48 us, so the two are on together for 2 us
/// at every turn-off of the high side (a shoot-through): `cargo test -p app write_half_bridge_shoot_through_example -- --ignored`
#[test]
#[ignore]
fn write_half_bridge_shoot_through_example() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
    let find = |n: &str| part_lib::EXAMPLES.iter().map(|(_, t)| serde_json::from_str::<part_lib::PartDef>(t).unwrap()).find(|d| d.name == n).unwrap();
    let fet = find("IRF540N");
    let mut s = sch_core::Schematic::default();
    let v1 = s.add(Kind::VSource, (0, 0), 0);
    s.components[v1].value = "48".into();
    label(&mut s, v1, "+", "SUP");
    label(&mut s, v1, "-", "GND");
    let part = |s: &mut sch_core::Schematic, kind: Kind, value: &str, fp: &str, at: (i32, i32), pins: [(&str, &str); 2]| {
        let k = s.add(kind, at, 0);
        s.components[k].value = value.into();
        if !fp.is_empty() {
            s.components[k].footprint = fp.into();
        }
        for (pin, net) in pins {
            label(s, k, pin, net);
        }
        k
    };
    // the gate drives: V2 floats on the switch node (a bootstrap driver's output), V3 sits on GND
    let v2 = part(&mut s, Kind::VSource, "PULSE(0 12 0 50n 50n 50u 100u)", "", (0, 30), [("+", "GH"), ("-", "SW")]);
    let v3 = part(&mut s, Kind::VSource, "PULSE(0 12 48u 50n 50n 50u 100u)", "", (0, 60), [("+", "GL"), ("-", "GND")]);
    s.components[v2].sim_only = true;
    s.components[v3].sim_only = true;
    part(&mut s, Kind::Resistor, "0.3", "R_2512", (20, 0), [("1", "SUP"), ("2", "BUS")]);
    part(&mut s, Kind::Resistor, "10", "", (20, 30), [("1", "GH"), ("2", "G1")]);
    part(&mut s, Kind::Resistor, "10", "", (20, 60), [("1", "GL"), ("2", "G2")]);
    part(&mut s, Kind::Resistor, "10", "R_2512", (70, 30), [("1", "SW"), ("2", "GND")]);
    part(&mut s, Kind::Capacitor, "100u", "CP_Radial_D10.0mm_P5.00mm", (35, 0), [("1", "BUS"), ("2", "GND")]);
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
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
    let find = |n: &str| part_lib::EXAMPLES.iter().map(|(_, t)| serde_json::from_str::<part_lib::PartDef>(t).unwrap()).find(|d| d.name == n).unwrap();
    let diode = find("1N4007");
    let mut s = sch_core::Schematic::default();
    let part = |s: &mut sch_core::Schematic, kind: Kind, value: &str, fp: &str, at: (i32, i32), pins: [(&str, &str); 2]| {
        let k = s.add(kind, at, 0);
        s.components[k].value = value.into();
        if !fp.is_empty() {
            s.components[k].footprint = fp.into();
        }
        for (pin, net) in pins {
            label(s, k, pin, net);
        }
        k
    };
    part(&mut s, Kind::VSource, "SIN(0 141.4 60) DIP(100m 60m)", "", (0, 0), [("+", "AC"), ("-", "N")]);
    part(&mut s, Kind::Resistor, "1", "R_2512", (15, 0), [("1", "AC"), ("2", "L")]);
    for (k, (a, kk)) in [("L", "DCP"), ("N", "DCP"), ("GND", "L"), ("GND", "N")].into_iter().enumerate() {
        let d = s.add_custom(diode.symbol(), &diode.default_value(), &diode.footprint_name(), (35, 15 * k as i32), 0);
        label(&mut s, d, "A", a);
        label(&mut s, d, "K", kk);
    }
    part(&mut s, Kind::Capacitor, "470u", "CP_Radial_D10.0mm_P5.00mm", (60, 0), [("1", "DCP"), ("2", "GND")]);
    part(&mut s, Kind::ISource, "300m", "", (75, 0), [("+", "GND"), ("-", "DCP")]);
    part(&mut s, Kind::Resistor, "10Meg", "", (60, 40), [("1", "N"), ("2", "GND")]);
    let mut v = serde_json::to_value(&s).unwrap();
    let settings = crate::schematic::SheetSettings { tran_stop: "250m".into(), tran_step: "20u".into(), ..Default::default() };
    crate::schematic::with_settings(&mut v, &settings);
    std::fs::write(root.join("mains_outage.schjson"), serde_json::to_string_pretty(&v).unwrap()).unwrap();
}
