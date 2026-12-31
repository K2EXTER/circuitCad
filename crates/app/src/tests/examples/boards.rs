//! The sample boards, the sheets of many footprints and the designs of several sheets or boards.

use super::*;

/// Generates docs/examples/rlc_board.pcbjson from the RLC example schematic:
/// `cargo test -p app write_example_board -- --ignored`
#[test]
#[ignore]
fn write_example_board() {
    use pcb_core::{Pad, Zone};
    let root = examples_dir();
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
    let root = examples_dir();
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

/// Writes scratch boards (imported + auto-placed + auto-routed) for looking at the 3D view:
/// `cargo test -p app write_3d_demos -- --ignored`
#[test]
#[ignore]
fn write_3d_demos() {
    let root = examples_dir();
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

/// Generates docs/examples/regulator_led.schjson (12 V -> LM7805 -> resistor -> LED):
/// `cargo test -p app write_library_demo -- --ignored`
#[test]
#[ignore]
fn write_library_demo() {
    let root = examples_dir();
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

/// Writes docs/examples/two_sheets.schjson (the regulator_led circuit split over two sheets, joined by the net label 5V):
/// `cargo test -p app write_two_sheets_example -- --ignored`
#[test]
#[ignore]
fn write_two_sheets_example() {
    let root = examples_dir();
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
    let root = examples_dir();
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
    let root = examples_dir();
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
    let root = examples_dir();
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
    let root = examples_dir();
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
    let root = examples_dir();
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
