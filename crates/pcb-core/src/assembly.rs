//! Assembly files: bill of materials and component placement list (CSV, JLCPCB-style columns).

use crate::model::*;
use std::collections::BTreeMap;

/// Natural order for designators: R2 before R10.
pub(crate) fn natural_key(refdes: &str) -> (String, u32, String) {
    let split = refdes.find(|c: char| c.is_ascii_digit()).unwrap_or(refdes.len());
    let (prefix, rest) = refdes.split_at(split);
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    (prefix.to_string(), digits.parse().unwrap_or(0), rest[digits.len()..].to_string())
}

fn csv(field: &str) -> String {
    if field.contains([',', '"', '\n']) { format!("\"{}\"", field.replace('"', "\"\"")) } else { field.to_string() }
}

/// The value as it is bought: simulation parameters written after it ("100u ESR=0.05") are dropped.
pub(crate) fn bom_value(value: &str) -> String {
    let mut words = value.split_whitespace();
    match (words.next(), words.clone().next()) {
        (Some(first), Some(_)) if words.all(|w| w.contains('=')) => first.to_string(),
        _ => value.trim().to_string(),
    }
}

/// The value in the bill of materials and the purchase list for a part with `footprint`: `bom_value`, and for a pin header that
/// stands for a supply on the schematic (its value is the voltage: "5") what is bought, "ピンヘッダ 1x2 (電源 5V)" (a usability
/// test found "5" as the part to buy, 2026-11-19).
pub(crate) fn bom_value_of(value: &str, footprint: &str) -> String {
    let v = bom_value(value);
    if let Some(rest) = footprint.strip_prefix("PinHeader_") {
        let volts = v.trim_end_matches(['V', 'v']);
        if !volts.is_empty() && volts.parse::<f64>().is_ok() {
            let size = rest.split('_').next().unwrap_or(rest);
            return format!("ピンヘッダ {size} (電源 {volts}V)");
        }
    }
    v
}

/// The pins in each of the two rows of a module that can stand in pin sockets: its footprint names it by its two rows as
/// `DIP<n>` (`RPI_PICO2_DIP40`, `ARDUINO_NANO_DIP30`, a display's `SEG7_0.56_DIP10`), not an IC's `DIP-8_W7.62` (that takes an IC
/// socket).
pub fn socket_rows(footprint: &str) -> Option<usize> {
    let n = footprint.split('_').skip(1).find_map(|t| t.strip_prefix("DIP")?.parse::<usize>().ok())?;
    (n >= 2 && n % 2 == 0).then_some(n / 2)
}

/// The pin sockets bought for the parts mounted in them (`Board::socketed`): (value, footprint, designator) for each, two to a
/// part ("ピンソケット 1x20", `PinSocket_1x20`, "U1-S1" and "U1-S2").
pub fn socket_items(board: &Board) -> Vec<(String, String, String)> {
    let mut out = vec![];
    for p in board.parts.iter().filter(|p| board.socketed.contains(&p.refdes) && !board.is_unfitted(&p.refdes)) {
        if let Some(n) = socket_rows(&p.footprint) {
            for k in 1..=2 {
                out.push((format!("ピンソケット 1x{n}"), format!("PinSocket_1x{n}"), format!("{}-S{k}", p.refdes)));
            }
        }
    }
    out
}

/// A footprint that is only copper on the board (a test point pad): nothing is bought or mounted for it, so it stays out of the
/// bill of materials, the placement list, the purchase list and the 3D view.
pub fn is_bare_copper(footprint: &str) -> bool {
    footprint.starts_with("TestPoint_")
}

/// Whether the part is bought and mounted: not a test point of bare copper, and not left out (`Board::unfitted`).
pub fn is_mounted(board: &Board, p: &Part) -> bool {
    !is_bare_copper(&p.footprint) && !board.is_unfitted(&p.refdes)
}

/// The names of the own fields of the parts, in order: a column each.
pub fn own_columns<'a>(parts: impl Iterator<Item = &'a MakerPart>) -> std::collections::BTreeSet<String> {
    parts.flat_map(|m| m.fields.keys().cloned()).collect()
}

/// One row per distinct (value, footprint), designators listed together. The maker and the maker's part number have columns of their
/// own when a part has one.
pub fn bom_csv(board: &Board) -> String {
    // parts with another LCSC number stay on their own row
    let mut groups: BTreeMap<(String, String, String, MakerPart), Vec<String>> = BTreeMap::new();
    for p in board.parts.iter().filter(|p| is_mounted(board, p)) {
        let lcsc = board.part_shops.get(&p.refdes).and_then(|s| s.get("lcsc")).map(|c| c.trim().to_string()).unwrap_or_default();
        groups.entry((bom_value_of(&p.value, &p.footprint), p.footprint.clone(), lcsc, board.part_mpn.get(&p.refdes).cloned().unwrap_or_default())).or_default().push(p.refdes.clone());
    }
    for (value, footprint, refdes) in socket_items(board) {
        groups.entry((value, footprint, String::new(), MakerPart::default())).or_default().push(refdes);
    }
    let mut rows: Vec<_> = groups.into_iter().map(|(k, mut r)| {
        r.sort_by_key(|x| natural_key(x));
        (k, r)
    }).collect();
    rows.sort_by_key(|(_, r)| natural_key(&r[0]));
    let with_mpn = rows.iter().any(|(k, _)| k.3.is_named());
    let own = own_columns(rows.iter().map(|(k, _)| &k.3));
    let mut out = String::from("Comment,Designator,Footprint,LCSC Part #");
    if with_mpn {
        out.push_str(",Manufacturer,MPN");
    }
    own.iter().for_each(|n| out.push_str(&format!(",{}", csv(n))));
    out.push('\n');
    for ((value, footprint, lcsc, m), refs) in rows {
        out.push_str(&format!("{},{},{},{}", csv(&value), csv(&refs.join(",")), csv(&footprint), csv(&lcsc)));
        if with_mpn {
            out.push_str(&format!(",{},{}", csv(&m.maker), csv(&m.number)));
        }
        own.iter().for_each(|n| out.push_str(&format!(",{}", csv(m.fields.get(n).map_or("", String::as_str)))));
        out.push('\n');
    }
    out
}

/// Surface-mount parts only (parts with a through-hole pad are hand-soldered). The rotation is
/// the part's rotation as seen from the top of the board, for both sides.
pub fn cpl_csv(board: &Board) -> String {
    let mut parts: Vec<&Part> = board
        .parts
        .iter()
        .filter(|p| is_mounted(board, p))
        .filter(|p| board.pads.iter().filter(|pad| pad.refdes == p.refdes).all(|pad| pad.drill.is_none()))
        .collect();
    parts.sort_by_key(|p| natural_key(&p.refdes));
    let mut out = String::from("Designator,Mid X,Mid Y,Layer,Rotation\n");
    for p in parts {
        let layer = if p.side == Side::Bottom { "Bottom" } else { "Top" };
        out.push_str(&format!("{},{:.4}mm,{:.4}mm,{layer},{}\n", csv(&p.refdes), p.pos.x, p.pos.y, (p.rot as u32 % 4) * 90));
    }
    out
}

/// (file name, contents) for the assembly service.
pub fn assembly_files(board: &Board) -> Vec<(String, String)> {
    vec![
        (format!("{}-BOM.csv", board.name), bom_csv(board)),
        (format!("{}-CPL.csv", board.name), cpl_csv(board)),
        (format!("{}-shopping.csv", board.name), crate::shops::purchase_csv(board, 1, true)),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn board() -> Board {
        let mut b = Board::new("demo", 40.0, 30.0);
        for (r, v, f, x) in [("R10", "10k", "R_0805", 5.0), ("R2", "10k", "R_0805", 10.0), ("C1", "100n", "C_0805", 15.0), ("J1", "Conn", "PinHeader_1x2", 25.0)] {
            b.set_part(Part { refdes: r.into(), value: v.into(), footprint: f.into(), pos: Point::new(x, 10.0), rot: 1, side: Side::Top }).unwrap();
        }
        b
    }

    /// A module (its footprint named for its two rows, DIP<n>) may stand in pin sockets: two sockets of n/2 are bought with it
    /// (the BOM and the purchase list), it stands `SOCKET_HEIGHT` higher in the 3D view on two socket bars, and an IC's DIP-8 is
    /// not a module.
    #[test]
    fn a_socketed_module_buys_its_sockets_and_stands_on_them() {
        assert_eq!((socket_rows("RPI_PICO2_DIP40"), socket_rows("ARDUINO_NANO_DIP30"), socket_rows("DIP-8_W7.62"), socket_rows("R_0805")), (Some(20), Some(15), None, None));
        let mut b = board();
        // two rows of four 2.54 mm apart (a pin header's pads), named as a module
        let mut fp = crate::footprints::get("PinHeader_2x4").unwrap();
        fp.name = "MY_MODULE_DIP8".into();
        b.add_footprint(fp);
        b.set_part(Part { refdes: "U1".into(), value: "MOD".into(), footprint: "MY_MODULE_DIP8".into(), pos: Point::new(20.0, 20.0), rot: 0, side: Side::Top }).unwrap();
        let top = |b: &Board| crate::model3d::part_boxes(b).iter().filter(|x| x.refdes == "U1").map(|x| x.hi[2]).fold(0.0, f64::max);
        let (soldered, h0) = (top(&b), crate::model3d::part_height_on(&b, &b.parts[4]));
        assert!(!bom_csv(&b).contains("ピンソケット"));
        b.socketed.push("U1".into());
        let csv = bom_csv(&b);
        assert!(csv.contains("ピンソケット 1x4,\"U1-S1,U1-S2\",PinSocket_1x4,"), "{csv}");
        let line = crate::shops::lines(&b).into_iter().find(|l| l.footprint == "PinSocket_1x4").unwrap();
        assert_eq!((line.qty, line.value.as_str()), (2, "ピンソケット 1x4"));
        assert!(!cpl_csv(&b).contains("U1-S"), "sockets are soldered by hand");
        let lift = crate::model3d::SOCKET_HEIGHT;
        assert!((top(&b) - soldered - lift).abs() < 1e-9 && (crate::model3d::part_height_on(&b, &b.parts[4]) - h0 - lift).abs() < 1e-9);
        // two socket bars, from the board up to the module
        let bars = crate::model3d::part_boxes(&b).into_iter().filter(|x| x.refdes == "U1" && (x.hi[2] - x.lo[2] - lift).abs() < 1e-9 && x.lo[2] == crate::model3d::BOARD_THICKNESS).count();
        assert_eq!(bars, 2);
        // a part that is not a module takes no sockets
        b.socketed = vec!["R2".into()];
        assert!(!bom_csv(&b).contains("ピンソケット"));
    }

    #[test]
    fn bom_groups_identical_parts_in_natural_order() {
        let csv = bom_csv(&board());
        let lines: Vec<&str> = csv.lines().collect();
        assert_eq!(lines[0], "Comment,Designator,Footprint,LCSC Part #");
        assert!(lines.contains(&"10k,\"R2,R10\",R_0805,"), "{csv}");
        assert!(lines.contains(&"100n,C1,C_0805,"));
        assert!(lines.contains(&"Conn,J1,PinHeader_1x2,"));
        assert_eq!(lines.len(), 4);
        // rows ordered by first designator: C, J, R
        assert!(lines[1].starts_with("100n") && lines[3].starts_with("10k"));
    }

    /// The own fields are columns after the maker's, for the parts that have one; the quotes keep a comma in its cell.
    #[test]
    fn an_own_field_is_a_column_of_both_lists() {
        let mut b = board();
        b.part_mpn.insert("R10".into(), MakerPart { fields: [("Shelf".to_string(), "A3, top".to_string())].into(), ..Default::default() });
        let csv = bom_csv(&b);
        assert!(csv.starts_with("Comment,Designator,Footprint,LCSC Part #,Shelf\n") && csv.contains("10k,R10,R_0805,,\"A3, top\"\n") && csv.contains("10k,R2,R_0805,,\n"), "{csv}");
        let buy = crate::shops::purchase_csv(&b, 1, false);
        assert!(buy.lines().next().unwrap().ends_with(",Shelf") && buy.contains(",\"A3, top\"\n"), "{buy}");
    }

    #[test]
    fn simulation_parameters_are_not_part_of_the_bom_value() {
        assert_eq!(bom_value("100u ESR=0.05"), "100u");
        assert_eq!(bom_value("100u DCR=0.05 ESL=2n"), "100u");
        assert_eq!(bom_value("10k"), "10k");
        assert_eq!(bom_value("Conn 2 pin"), "Conn 2 pin");
    }

    #[test]
    fn a_test_point_pad_is_neither_bought_nor_placed() {
        let mut b = board();
        b.set_part(Part { refdes: "TP1".into(), value: "TP".into(), footprint: "TestPoint_Pad_D1.5mm".into(), pos: Point::new(30.0, 20.0), rot: 0, side: Side::Top }).ok();
        assert!(!bom_csv(&b).contains("TP1"));
        assert!(!cpl_csv(&b).contains("TP1"));
        assert!(!crate::shops::purchase_csv(&b, 1, false).contains("TP1"));
    }

    #[test]
    fn a_part_that_is_not_fitted_is_in_no_list_and_a_makers_number_has_its_column() {
        let mut b = board();
        b.unfitted.push("R2".into());
        let sheet = crate::assembly_sheet::assembly_svg(&b, &[]).unwrap();
        let (list, left_out) = sheet.split_once("実装しない部品").unwrap();
        for text in [bom_csv(&b), cpl_csv(&b), crate::shops::purchase_csv(&b, 1, false), list.to_string()] {
            assert!(text.contains("C1") && !text.contains("R2"), "{text}");
        }
        assert!(left_out.contains("R2"));
        assert!(!crate::model3d::part_boxes(&b).iter().any(|x| x.refdes == "R2"));
        b.part_mpn.insert("R10".into(), MakerPart { maker: "YAGEO".into(), number: "RC0805FR-0710KL".into(), ..Default::default() });
        assert!(bom_csv(&b).starts_with("Comment,Designator,Footprint,LCSC Part #,Manufacturer,MPN\n"));
        assert!(bom_csv(&b).contains("10k,R10,R_0805,,YAGEO,RC0805FR-0710KL\n"));
        let l = crate::shops::lines(&b).into_iter().find(|l| l.value == "10k").unwrap();
        assert_eq!(l.mpn.number, "RC0805FR-0710KL");
        assert!(l.sources[1].url().ends_with("RC0805FR-0710KL"), "the shops are searched for the maker's number");
    }

    #[test]
    fn cpl_lists_only_surface_mount_parts() {
        let csv = cpl_csv(&board());
        assert!(csv.contains("C1,15.0000mm,10.0000mm,Top,90"), "{csv}");
        assert!(csv.contains("R2,"));
        assert!(!csv.contains("J1"), "through-hole header must not be placed by machine");
        assert_eq!(csv.lines().count(), 4);
    }

    #[test]
    fn natural_sorting() {
        let mut v = vec!["R10", "R2", "C3", "R1"];
        v.sort_by_key(|x| natural_key(x));
        assert_eq!(v, ["C3", "R1", "R2", "R10"]);
    }
}
