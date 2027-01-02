//! Import a schematic netlist into a board.

use crate::model::*;

#[derive(Clone, Debug)]
pub struct NetlistPart {
    pub refdes: String,
    pub value: String,
    pub footprint: String,
}

#[derive(Clone, Debug)]
pub struct NetlistNet {
    pub name: String,
    /// (refdes, pin)
    pub pins: Vec<(String, String)>,
}

#[derive(Clone, Debug, Default)]
pub struct ImportReport {
    pub added: Vec<String>,
    pub removed: Vec<String>,
    pub updated: usize,
    pub warnings: Vec<String>,
}

/// Take the shop part numbers of the schematic's library parts (reference designator, shop id -> number).
/// Parts that left the board or have no number any more are forgotten.
pub fn import_shops(board: &mut Board, shops: &[(String, std::collections::BTreeMap<String, String>)]) {
    board.part_shops = shops
        .iter()
        .filter(|(r, s)| !s.is_empty() && board.parts.iter().any(|p| &p.refdes == r))
        .cloned()
        .collect();
}

/// What the schematic says for buying a part: (reference designator, maker, maker's number, own fields).
pub type Bought = (String, String, String, std::collections::BTreeMap<String, String>);
type Build = (Vec<String>, std::collections::BTreeMap<String, MakerPart>);

fn build_of(board: &Board, unfitted: &[String], mpn: &[Bought]) -> Build {
    let here = |r: &String| board.parts.iter().any(|p| &p.refdes == r);
    let unfitted = unfitted.iter().filter(|r| here(r)).cloned().collect::<std::collections::BTreeSet<_>>().into_iter().collect();
    let mpn = mpn.iter().filter(|(r, ..)| here(r)).map(|(r, maker, number, fields)| (r.clone(), MakerPart { maker: maker.clone(), number: number.clone(), fields: fields.clone() })).collect();
    (unfitted, mpn)
}

/// Take from the schematic which parts are not fitted, and the makers' part numbers (reference designator, maker, number).
pub fn import_build(board: &mut Board, unfitted: &[String], mpn: &[Bought]) {
    (board.unfitted, board.part_mpn) = build_of(board, unfitted, mpn);
}

/// The parts `import_build` would change: fitted or not, or another maker's number.
pub fn build_changes(board: &Board, unfitted: &[String], mpn: &[Bought]) -> Vec<String> {
    let (left, numbers) = build_of(board, unfitted, mpn);
    board.parts.iter().map(|p| &p.refdes).filter(|r| left.contains(r) != board.is_unfitted(r) || numbers.get(*r) != board.part_mpn.get(*r)).cloned().collect()
}

/// Take the sheet of each part (reference designator, sheet name). Nothing is kept when all parts are on one sheet.
pub fn import_sheets(board: &mut Board, sheets: &[(String, String)]) {
    let one = sheets.first().is_none_or(|f| sheets.iter().all(|(_, s)| *s == f.1));
    board.part_sheets = if one { Default::default() } else { sheets.iter().filter(|(r, _)| board.parts.iter().any(|p| &p.refdes == r)).cloned().collect() };
}

/// Take the pin-trading rules of the schematic's library parts (reference designator, rules). Parts that left the board or have
/// no rules any more are forgotten, and so are the trades of parts that left.
pub fn import_swaps(board: &mut Board, swaps: &[(String, crate::swap::SwapSpec)]) {
    board.swap_specs = swaps.iter().filter(|(r, s)| !s.gates.is_empty() && board.parts.iter().any(|p| &p.refdes == r)).cloned().collect();
    let parts: Vec<String> = board.parts.iter().map(|p| p.refdes.clone()).collect();
    board.pin_map.retain(|r, _| parts.contains(r));
}

/// Net currents (A) and differential pairs the schematic declares, by net name.
#[derive(Clone, Debug, Default)]
pub struct NetHints {
    pub currents: Vec<(String, f64)>,
    pub pairs: Vec<(String, String)>,
    /// The table of requirements: net roles, parts that belong together, distances to keep (`requirements::import_requirements`).
    pub requirements: design_spec::DesignSpec,
}

/// Take the schematic's declarations for nets that have pads on the board: a current replaces the board's
/// for that net; a pair is added unless the board has it already. What the board declares for other nets stays.
/// Returns how many currents and pairs were taken.
pub fn import_hints(board: &mut Board, hints: &NetHints) -> (usize, usize) {
    let (nc, np, _) = import_hints_report(board, hints);
    (nc, np)
}

/// `import_hints`, and also what became of the table of requirements (the rows that reached nothing are in `unmatched`).
pub fn import_hints_report(board: &mut Board, hints: &NetHints) -> (usize, usize, crate::requirements::RequirementsImport) {
    let on_board = |n: &str| board.pads.iter().any(|p| p.net == n);
    let currents: Vec<&(String, f64)> = hints.currents.iter().filter(|(n, a)| *a > 0.0 && on_board(n)).collect();
    let pairs: Vec<&(String, String)> = hints.pairs.iter().filter(|(p, n)| on_board(p) && on_board(n)).collect();
    let (nc, mut np) = (currents.len(), 0);
    let currents: Vec<(String, f64)> = currents.into_iter().cloned().collect();
    let pairs: Vec<(String, String)> = pairs.into_iter().cloned().collect();
    for (n, a) in currents {
        board.net_currents.insert(n, a);
    }
    for (p, n) in pairs {
        if !board.diff_pairs.iter().any(|d| (d.p == p && d.n == n) || (d.p == n && d.n == p)) {
            board.diff_pairs.push(crate::diffpair::DiffPair::new(&format!("{p}/{n}"), &p, &n));
            np += 1;
        }
    }
    let req = crate::requirements::import_requirements(board, &hints.requirements);
    (nc, np, req)
}

/// Synchronise the board with the netlist: add new parts (outside the board, ready to be
/// dragged in), update value/footprint of existing ones while keeping their position,
/// remove parts that left the schematic, and assign nets to pads.
/// A net that only got another name takes its pours, vias and rules along (`changes::changes` tells what will change before it is done).
pub fn import(board: &mut Board, parts: &[NetlistPart], nets: &[NetlistNet]) -> ImportReport {
    crate::changes::import_but(board, parts, nets, &[])
}

/// The import itself: the parts and the nets of the pads.
pub(crate) fn take(board: &mut Board, parts: &[NetlistPart], nets: &[NetlistNet]) -> ImportReport {
    let mut rep = ImportReport::default();

    let gone: Vec<String> =
        board.parts.iter().filter(|b| !parts.iter().any(|p| p.refdes == b.refdes)).map(|b| b.refdes.clone()).collect();
    for r in gone {
        board.remove_part(&r);
        rep.removed.push(r);
    }

    let (lo, hi) = board.bounds().unwrap_or((Point::default(), Point::default()));
    for np in parts {
        match board.parts.iter().find(|b| b.refdes == np.refdes).cloned() {
            Some(existing) => {
                let part = Part { value: np.value.clone(), footprint: np.footprint.clone(), ..existing };
                match board.set_part(part) {
                    Ok(()) => rep.updated += 1,
                    Err(e) => rep.warnings.push(format!("{}: {e}", np.refdes)),
                }
            }
            None => {
                let k = rep.added.len();
                let pos = Point::new(hi.x + 8.0 + (k / 6) as f64 * 14.0, lo.y + 4.0 + (k % 6) as f64 * 9.0);
                let part = Part { refdes: np.refdes.clone(), value: np.value.clone(), footprint: np.footprint.clone(), pos, rot: 0, side: Side::Top };
                match board.set_part(part) {
                    Ok(()) => rep.added.push(np.refdes.clone()),
                    Err(e) => rep.warnings.push(format!("{}: {e}", np.refdes)),
                }
            }
        }
    }

    for p in board.pads.iter_mut().filter(|p| !p.refdes.is_empty()) {
        p.net.clear();
    }
    // the pin that carries the schematic's pin (pins that were traded, `swap`)
    let carrier = |board: &Board, r: &str, pin: &str| -> String {
        board.pin_map.get(r).and_then(|m| m.iter().find(|(_, src)| src.as_str() == pin).map(|(p, _)| p.clone())).unwrap_or_else(|| pin.to_string())
    };
    for net in nets {
        for (r, pin) in &net.pins {
            // every pad of the pin gets the net (a tab or exposed pad may share the pin number)
            let mut found = false;
            let pin = &carrier(board, r, pin);
            for p in board.pads.iter_mut().filter(|p| &p.refdes == r && &p.pin == pin) {
                p.net = net.name.clone();
                found = true;
            }
            if !found && board.parts.iter().any(|b| &b.refdes == r) {
                rep.warnings.push(format!("{r} のピン {pin} がフットプリントにありません"));
            }
        }
    }
    rep
}

/// What differs between a netlist and the board (what `import` would change).
#[derive(Default, Clone, Debug)]
pub struct NetlistDiff {
    /// Parts only the schematic has.
    pub added: Vec<String>,
    /// Parts only the board has.
    pub removed: Vec<String>,
    /// Parts whose value or footprint differs.
    pub changed: Vec<String>,
    /// Pads whose net differs from the schematic's.
    pub nets: usize,
}

impl NetlistDiff {
    pub fn is_empty(&self) -> bool {
        self.added.is_empty() && self.removed.is_empty() && self.changed.is_empty() && self.nets == 0
    }

    /// A different net or a part on one side only makes the board another circuit; a value or footprint alone does not.
    pub fn blocking(&self) -> bool {
        !self.added.is_empty() || !self.removed.is_empty() || self.nets > 0
    }

    /// "追加 2 (R3 C4) / 削除 1 …", for the status line and the tooltip.
    pub fn summary(&self) -> String {
        let list = |v: &Vec<String>| {
            let shown: Vec<&str> = v.iter().take(4).map(|s| s.as_str()).collect();
            format!("{} ({}{})", v.len(), shown.join(" "), if v.len() > 4 { " …" } else { "" })
        };
        let mut t = vec![];
        if !self.added.is_empty() {
            t.push(format!("追加 {}", list(&self.added)));
        }
        if !self.removed.is_empty() {
            t.push(format!("削除 {}", list(&self.removed)));
        }
        if !self.changed.is_empty() {
            t.push(format!("値・形が違う {}", list(&self.changed)));
        }
        if self.nets > 0 {
            t.push(format!("つなぎが違うパッド {}", self.nets));
        }
        t.join(" / ")
    }
}

/// How the board differs from the netlist, without changing it.
pub fn diff(board: &Board, parts: &[NetlistPart], nets: &[NetlistNet]) -> NetlistDiff {
    let mut d = NetlistDiff::default();
    for p in parts {
        match board.parts.iter().find(|b| b.refdes == p.refdes) {
            None => d.added.push(p.refdes.clone()),
            Some(b) if b.value != p.value || b.footprint != p.footprint => d.changed.push(p.refdes.clone()),
            Some(_) => {}
        }
    }
    d.removed = board.parts.iter().filter(|b| !parts.iter().any(|p| p.refdes == b.refdes)).map(|b| b.refdes.clone()).collect();
    let expected: std::collections::HashMap<(&str, &str), &str> = nets.iter().flat_map(|n| n.pins.iter().map(move |(r, p)| ((r.as_str(), p.as_str()), n.name.as_str()))).collect();
    // a traded pad carries the net of the schematic pin it was traded for
    let source = |p: &Pad| -> String { board.pin_map.get(&p.refdes).and_then(|m| m.get(&p.pin)).cloned().unwrap_or_else(|| p.pin.clone()) };
    d.nets = board
        .pads
        .iter()
        .filter(|p| !p.refdes.is_empty() && parts.iter().any(|q| q.refdes == p.refdes))
        .filter(|p| p.net != expected.get(&(p.refdes.as_str(), source(p).as_str())).copied().unwrap_or(""))
        .count();
    d
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{drc, ratsnest::ratsnest};

    fn parts() -> Vec<NetlistPart> {
        vec![
            NetlistPart { refdes: "R1".into(), value: "10k".into(), footprint: "R_0805".into() },
            NetlistPart { refdes: "R2".into(), value: "1k".into(), footprint: "R_0805".into() },
            NetlistPart { refdes: "R3".into(), value: "1k".into(), footprint: "R_0805".into() },
        ]
    }

    fn nets() -> Vec<NetlistNet> {
        let n = |name: &str, pins: &[(&str, &str)]| NetlistNet {
            name: name.into(),
            pins: pins.iter().map(|(r, p)| (r.to_string(), p.to_string())).collect(),
        };
        vec![n("VCC", &[("R1", "1")]), n("MID", &[("R1", "2"), ("R2", "1"), ("R3", "1")]), n("GND", &[("R2", "2"), ("R3", "2")])]
    }

    #[test]
    fn a_schematic_saved_with_the_old_18650_holder_footprint_still_imports() {
        let mut b = Board::new("t", 100.0, 40.0);
        let parts = [NetlistPart { refdes: "BT1".into(), value: "LIION_18650".into(), footprint: "BatteryHolder_18650".into() }];
        let nets = [NetlistNet { name: "BAT".into(), pins: vec![("BT1".into(), "1".into())] }, NetlistNet { name: "GND".into(), pins: vec![("BT1".into(), "2".into())] }];
        let rep = import(&mut b, &parts, &nets);
        assert!(rep.warnings.is_empty(), "{:?}", rep.warnings);
        let pads: Vec<&Pad> = b.pads.iter().filter(|p| p.refdes == "BT1").collect();
        assert_eq!(pads.len(), 2);
        assert!((pads[0].pos.dist(pads[1].pos) - 77.0).abs() < 1e-9, "the pads are those of the holder, 77 mm apart");
        assert!(pads.iter().all(|p| !p.net.is_empty()));
    }

    #[test]
    fn import_places_parts_outside_board_and_assigns_nets() {
        let mut b = Board::new("t", 30.0, 20.0);
        let rep = import(&mut b, &parts(), &nets());
        assert_eq!(rep.added.len(), 3);
        assert!(rep.warnings.is_empty(), "{:?}", rep.warnings);
        assert_eq!(b.pads.len(), 6);
        assert!(b.parts.iter().all(|p| p.pos.x > 30.0));
        let net_of = |r: &str, pin: &str| b.pads.iter().find(|p| p.refdes == r && p.pin == pin).unwrap().net.clone();
        assert_eq!(net_of("R1", "2"), "MID");
        assert_eq!(net_of("R3", "2"), "GND");
    }

    #[test]
    fn a_traded_pin_keeps_its_trade_through_a_new_import() {
        let mut b = Board::new("t", 30.0, 20.0);
        import(&mut b, &parts(), &nets());
        // R2 pin 1 (MID) and pin 2 (GND) trade nets, as `swap` would record
        b.pin_map.insert("R2".into(), [("1".to_string(), "2".to_string()), ("2".to_string(), "1".to_string())].into());
        for p in b.pads.iter_mut().filter(|p| p.refdes == "R2") {
            p.net = if p.pin == "1" { "GND".into() } else { "MID".into() };
        }
        assert_eq!(diff(&b, &parts(), &nets()).nets, 0, "the trade is meant, not a difference");
        import(&mut b, &parts(), &nets());
        let net_of = |r: &str, pin: &str| b.pads.iter().find(|p| p.refdes == r && p.pin == pin).unwrap().net.clone();
        assert_eq!((net_of("R2", "1"), net_of("R2", "2")), ("GND".to_string(), "MID".to_string()));
    }

    #[test]
    fn sheets_are_kept_only_when_the_circuit_has_more_than_one() {
        let mut b = Board::new("t", 30.0, 20.0);
        import(&mut b, &parts(), &nets());
        let sheet = |r: &str, s: &str| (r.to_string(), s.to_string());
        import_sheets(&mut b, &[sheet("R1", "電源"), sheet("R2", "電源"), sheet("R3", "電源")]);
        assert!(b.part_sheets.is_empty(), "one sheet is nothing to tell apart");
        import_sheets(&mut b, &[sheet("R1", "電源"), sheet("R2", "制御"), sheet("R9", "制御")]);
        assert_eq!(b.part_sheets.len(), 2, "a part that is not on the board is left out: {:?}", b.part_sheets);
        import_sheets(&mut b, &[]);
        assert!(b.part_sheets.is_empty());
    }

    #[test]
    fn reimport_keeps_positions_and_removes_deleted_parts() {
        let mut b = Board::new("t", 30.0, 20.0);
        import(&mut b, &parts(), &nets());
        b.place_part("R1", Point::new(10.0, 10.0), 1);
        let mut p2 = parts();
        p2.pop(); // R3 removed from schematic
        let rep = import(&mut b, &p2, &nets());
        assert_eq!(rep.removed, vec!["R3".to_string()]);
        assert_eq!(rep.updated, 2);
        let r1 = b.parts.iter().find(|p| p.refdes == "R1").unwrap();
        assert_eq!((r1.pos.x, r1.pos.y, r1.rot), (10.0, 10.0, 1));
        assert_eq!(b.pads.len(), 4);
        assert_eq!(b.silk.iter().filter(|s| s.refdes == "R3").count(), 0);
        // R3 pins are gone, so the netlist reference must not produce a pad
        assert!(b.pads.iter().all(|p| p.refdes != "R3"));
    }

    #[test]
    fn rotation_turns_pads_vertical() {
        let mut b = Board::new("t", 30.0, 20.0);
        import(&mut b, &parts(), &nets());
        b.place_part("R1", Point::new(10.0, 10.0), 1);
        let p: Vec<_> = b.pads.iter().filter(|p| p.refdes == "R1").collect();
        assert!((p[0].pos.x - 10.0).abs() < 1e-9 && (p[0].pos.y - 10.0 + 0.9125).abs() < 1e-9);
        assert_eq!(p[0].shape, PadShape::default_round(1.4, 1.025));
    }

    #[test]
    fn unknown_pin_and_footprint_are_reported() {
        let mut b = Board::new("t", 30.0, 20.0);
        let mut ps = parts();
        ps[2].footprint = "NOPE".into();
        let mut ns = nets();
        ns[0].pins.push(("R1".into(), "9".into()));
        let rep = import(&mut b, &ps, &ns);
        assert_eq!(rep.warnings.len(), 2, "{:?}", rep.warnings);
    }

    #[test]
    fn ratsnest_shrinks_as_routing_progresses() {
        let mut b = Board::new("t", 30.0, 20.0);
        import(&mut b, &parts(), &nets());
        // MID net has 3 pads in 3 groups -> 2 airwires; VCC single pad and GND 2 pads -> 1
        let w = ratsnest(&b);
        assert_eq!(w.iter().filter(|a| a.net == "MID").count(), 2);
        assert_eq!(w.iter().filter(|a| a.net == "GND").count(), 1);
        assert_eq!(w.iter().filter(|a| a.net == "VCC").count(), 0);
        // route R1.2 to R2.1
        let a = b.pads.iter().find(|p| p.refdes == "R1" && p.pin == "2").unwrap().pos;
        let c = b.pads.iter().find(|p| p.refdes == "R2" && p.pin == "1").unwrap().pos;
        b.tracks.push(Track { side: Side::Top, a, b: c, width: 0.25 });
        let w = ratsnest(&b);
        assert_eq!(w.iter().filter(|a| a.net == "MID").count(), 1);
    }

    #[test]
    fn drc_detects_net_short() {
        let mut b = Board::new("t", 30.0, 20.0);
        import(&mut b, &parts(), &nets());
        let a = b.pads.iter().find(|p| p.refdes == "R1" && p.pin == "1").unwrap().pos; // VCC
        let c = b.pads.iter().find(|p| p.refdes == "R2" && p.pin == "2").unwrap().pos; // GND
        assert!(drc::shorts(&b).is_empty());
        b.tracks.push(Track { side: Side::Top, a, b: c, width: 0.25 });
        let s = drc::shorts(&b);
        assert_eq!(s.len(), 1);
        assert!(s[0].message.contains("VCC") && s[0].message.contains("GND"));
    }

    #[test]
    fn all_footprints_resolve() {
        for n in crate::footprints::names() {
            assert!(crate::footprints::get(&n).is_some(), "{n}");
        }
    }
}

#[cfg(test)]
mod hint_tests {
    use super::*;

    #[test]
    fn schematic_declarations_become_board_currents_and_pairs() {
        let mut b = Board::new("t", 50.0, 50.0);
        for n in ["VIN", "D+", "D-"] {
            let mut p = Pad::new(Point::new(0.0, 0.0), PadShape::Circle { d: 1.0 }, None, Side::Top);
            p.net = n.into();
            b.pads.push(p);
        }
        b.net_currents.insert("OTHER".into(), 2.0);
        let h = NetHints { currents: vec![("VIN".into(), 1.5), ("ABSENT".into(), 1.0)], pairs: vec![("D+".into(), "D-".into()), ("X".into(), "Y".into())], ..Default::default() };
        assert_eq!(import_hints(&mut b, &h), (1, 1));
        assert_eq!(b.net_currents.get("VIN"), Some(&1.5));
        assert_eq!(b.net_currents.get("OTHER"), Some(&2.0), "the board's own settings stay");
        assert_eq!(b.diff_pairs.len(), 1);
        assert_eq!(import_hints(&mut b, &h).1, 0, "a pair the board has is not added twice");
    }
}
