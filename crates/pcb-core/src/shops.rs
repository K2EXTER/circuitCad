//! Shopping list: what to buy for the board, and where (shops with a good reach from Japan).
//! A library part can carry the shop's own part number (`Board::part_shops`); every other part gets a link
//! to the shop's search page, so no shop site has to be read by the program.

use crate::model::*;
use std::collections::BTreeMap;

pub struct Shop {
    pub id: &'static str,
    pub name: &'static str,
    /// Search page for a keyword (already percent-encoded).
    search: fn(&str) -> String,
    /// The page of a part number.
    item: fn(&str) -> String,
}

pub const SHOPS: &[Shop] = &[
    Shop {
        id: "akizuki",
        name: "秋月電子通商",
        search: |kw| format!("https://akizukidenshi.com/catalog/goods/search.aspx?search=x&keyword={kw}"),
        item: |code| format!("https://akizukidenshi.com/catalog/g/g{code}/"),
    },
    Shop {
        id: "digikey",
        name: "DigiKey",
        search: |kw| format!("https://www.digikey.jp/ja/products/result?keywords={kw}"),
        item: |code| format!("https://www.digikey.jp/ja/products/result?keywords={}", encode(code)),
    },
    Shop {
        id: "lcsc",
        name: "LCSC (JLCPCB)",
        search: |kw| format!("https://www.lcsc.com/search?q={kw}"),
        item: |code| format!("https://www.lcsc.com/product-detail/{code}.html"),
    },
];

pub fn shop(id: &str) -> Option<&'static Shop> {
    SHOPS.iter().find(|s| s.id == id)
}

/// Percent-encode a query value (UTF-8 bytes; letters, digits and `-._~` stay).
fn encode(text: &str) -> String {
    let mut out = String::new();
    for b in text.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// The package families whose short name a shop knows ("DIP-8", "SOT-23", "TO-92"): the footprint's name up to its first `_`.
const PACKAGES: &[&str] = &["DIP", "SOIC", "SOP", "SSOP", "TSSOP", "MSOP", "SOT", "TO-", "QFP", "TQFP", "LQFP", "QFN", "DFN", "SOD", "SMA", "SMB"];

/// What to type in a shop's search box: the value and what a shop knows of the footprint: the chip size ("10k R_0805" -> "10k 0805"),
/// a package's short name ("NE555 DIP-8_W7.62" -> "NE555 DIP-8"), a pin header as such ("ピンヘッダ 1x2"); a footprint name of this
/// program alone (R_Axial_10.16, CP_Elec_6.3x5.4) is left out, a shop would find nothing with it (2026-11-19).
pub fn search_keyword(value: &str, footprint: &str) -> String {
    if let Some(rest) = footprint.strip_prefix("PinHeader_") {
        return format!("ピンヘッダ {}", rest.split('_').next().unwrap_or(rest));
    }
    let v = crate::assembly::bom_value_of(value, footprint);
    if let Some(size) = footprint.split(['_', '-']).find(|t| t.len() == 4 && t.chars().all(|c| c.is_ascii_digit())) {
        return format!("{v} {size}");
    }
    let head = footprint.split('_').next().unwrap_or("");
    if PACKAGES.iter().any(|p| head.starts_with(p)) && !v.to_ascii_uppercase().contains(&head.to_ascii_uppercase()) {
        return format!("{v} {head}");
    }
    v
}

/// How a shop is reached for one line of the list.
#[derive(Clone, Debug, PartialEq)]
pub enum Source {
    /// The shop's part number and the page of it.
    Code { number: String, url: String },
    /// Not known: the shop's search page for the value.
    Search { url: String },
}

impl Source {
    pub fn url(&self) -> &str {
        match self {
            Source::Code { url, .. } | Source::Search { url } => url,
        }
    }
    pub fn number(&self) -> &str {
        match self {
            Source::Code { number, .. } => number,
            Source::Search { .. } => "",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Line {
    pub value: String,
    pub footprint: String,
    pub refdes: Vec<String>,
    /// Pieces for one board.
    pub qty: usize,
    /// The maker, the maker's part number and the own fields (empty when the schematic has none).
    pub mpn: MakerPart,
    /// One entry per shop of `SHOPS`, in the same order.
    pub sources: Vec<Source>,
}

/// A chip resistor, capacitor, coil, bead or LED (a size code such as 0603 in the footprint): tiny and cheap, easily dropped,
/// blown or lost, so it is bought with a few spares.
fn is_chip(footprint: &str) -> bool {
    let f = footprint.to_ascii_uppercase();
    let sized = f.split(['_', '-']).any(|t| t.len() == 4 && t.chars().all(|c| c.is_ascii_digit()));
    sized && ["R_", "C_", "L_", "LED", "FB_"].iter().any(|p| f.starts_with(p))
}

impl Line {
    /// Pieces to buy on top of what `boards` boards need: for chip parts, 2 or a tenth of the total, whichever is more; none
    /// for ICs, connectors and the like (a rule of thumb, not a data sheet figure).
    pub fn spare(&self, boards: usize) -> usize {
        if is_chip(&self.footprint) { (self.qty * boards.max(1)).div_ceil(10).max(2) } else { 0 }
    }
}

/// One line per distinct (value, footprint, maker's number, shop numbers).
pub fn lines(board: &Board) -> Vec<Line> {
    type Key = (String, String, BTreeMap<String, String>, MakerPart);
    let mut groups: BTreeMap<Key, Vec<String>> = BTreeMap::new();
    for p in board.parts.iter().filter(|p| crate::assembly::is_mounted(board, p)) {
        let codes = board.part_shops.get(&p.refdes).cloned().unwrap_or_default();
        groups.entry((crate::assembly::bom_value_of(&p.value, &p.footprint), p.footprint.clone(), codes, board.part_mpn.get(&p.refdes).cloned().unwrap_or_default())).or_default().push(p.refdes.clone());
    }
    for (value, footprint, refdes) in crate::assembly::socket_items(board) {
        groups.entry((value, footprint, BTreeMap::new(), MakerPart::default())).or_default().push(refdes);
    }
    let mut out: Vec<Line> = groups
        .into_iter()
        .map(|((value, footprint, codes, mpn), mut refdes)| {
            refdes.sort_by_key(|r| crate::assembly::natural_key(r));
            // the maker's own number finds the very part
            let keyword = encode(&if mpn.number.is_empty() { search_keyword(&value, &footprint) } else { mpn.number.clone() });
            let sources = SHOPS
                .iter()
                .map(|s| match codes.get(s.id).map(|c| c.trim()).filter(|c| !c.is_empty()) {
                    Some(number) => Source::Code { number: number.to_string(), url: (s.item)(number) },
                    None => Source::Search { url: (s.search)(&keyword) },
                })
                .collect();
            Line { qty: refdes.len(), value, footprint, refdes, mpn, sources }
        })
        .collect();
    out.sort_by_key(|l| crate::assembly::natural_key(&l.refdes[0]));
    out
}

fn csv(field: &str) -> String {
    if field.contains([',', '"', '\n']) { format!("\"{}\"", field.replace('"', "\"\"")) } else { field.to_string() }
}

/// The list as CSV for `boards` boards: `Qty` is the pieces for all of them, `Spare` the extra pieces of chip parts (0 with
/// `spare` off) and `Buy` their sum.
pub fn purchase_csv(board: &Board, boards: usize, spare: bool) -> String {
    let boards = boards.max(1);
    let mut out = String::from("Value,Footprint,Designator,Qty,Spare,Buy");
    for s in SHOPS {
        out.push_str(&format!(",{0} Part #,{0} Link", s.id));
    }
    let lines = lines(board);
    let with_mpn = lines.iter().any(|l| l.mpn.is_named());
    let own = crate::assembly::own_columns(lines.iter().map(|l| &l.mpn));
    if with_mpn {
        out.push_str(",Manufacturer,MPN");
    }
    own.iter().for_each(|n| out.push_str(&format!(",{}", csv(n))));
    out.push('\n');
    for l in lines {
        let (need, extra) = (l.qty * boards, if spare { l.spare(boards) } else { 0 });
        out.push_str(&format!("{},{},{},{},{},{}", csv(&l.value), csv(&l.footprint), csv(&l.refdes.join(" ")), need, extra, need + extra));
        for s in &l.sources {
            out.push_str(&format!(",{},{}", csv(s.number()), csv(s.url())));
        }
        if with_mpn {
            out.push_str(&format!(",{},{}", csv(&l.mpn.maker), csv(&l.mpn.number)));
        }
        own.iter().for_each(|n| out.push_str(&format!(",{}", csv(l.mpn.fields.get(n).map_or("", String::as_str)))));
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn board() -> Board {
        let mut b = Board::new("demo", 40.0, 30.0);
        for (r, v, f, x) in [("R1", "10k", "R_0805", 5.0), ("R2", "10k", "R_0805", 10.0), ("U1", "LM358", "SOT-23", 15.0)] {
            b.set_part(Part { refdes: r.into(), value: v.into(), footprint: f.into(), pos: Point::new(x, 10.0), rot: 0, side: Side::Top }).unwrap();
        }
        b
    }

    #[test]
    fn keyword_uses_the_chip_size() {
        assert_eq!(search_keyword("10k", "R_0805"), "10k 0805");
        // a footprint name only this program knows is left out (found by a usability test, 2026-11-19: "NE555 DIP-8_W7.62")
        assert_eq!(search_keyword("100u ESR=0.05", "CP_Elec_6.3x5.4"), "100u");
        assert_eq!(search_keyword("NE555", "DIP-8_W7.62"), "NE555 DIP-8");
        assert_eq!(search_keyword("2N3904", "TO-92"), "2N3904 TO-92");
        assert_eq!(search_keyword("10k", "R_Axial_10.16"), "10k");
        assert_eq!(search_keyword("5", "PinHeader_1x2_PM"), "ピンヘッダ 1x2");
        assert_eq!(crate::assembly::bom_value_of("5", "PinHeader_1x2_PM"), "ピンヘッダ 1x2 (電源 5V)");
        assert_eq!(crate::assembly::bom_value_of("3.3V", "PinHeader_1x2_PM"), "ピンヘッダ 1x2 (電源 3.3V)");
        assert_eq!(crate::assembly::bom_value_of("CONN", "PinHeader_1x4"), "CONN", "a header that is not a supply keeps its value");
        assert_eq!(crate::assembly::bom_value_of("50k POS=100", "Pot_1x3_P2.54"), "50k");
    }

    #[test]
    fn unknown_parts_link_to_a_search_and_known_ones_to_the_page() {
        let mut b = board();
        b.part_shops.insert("U1".into(), BTreeMap::from([("lcsc".to_string(), "C7950".to_string())]));
        let l = lines(&b);
        assert_eq!(l.len(), 2);
        let r = l.iter().find(|x| x.value == "10k").unwrap();
        assert_eq!(r.qty, 2);
        assert!(r.sources.iter().all(|s| matches!(s, Source::Search { .. })));
        assert!(r.sources[2].url().ends_with("q=10k%200805"));
        let u = l.iter().find(|x| x.value == "LM358").unwrap();
        assert_eq!(u.sources[2], Source::Code { number: "C7950".into(), url: "https://www.lcsc.com/product-detail/C7950.html".into() });
        assert!(matches!(u.sources[0], Source::Search { .. }));
    }

    #[test]
    fn same_value_with_other_numbers_stays_apart() {
        let mut b = board();
        b.part_shops.insert("R2".into(), BTreeMap::from([("akizuki".to_string(), "R-00001".to_string())]));
        assert_eq!(lines(&b).iter().filter(|x| x.value == "10k").count(), 2);
    }

    #[test]
    fn csv_multiplies_by_boards() {
        let text = purchase_csv(&board(), 5, false);
        assert!(text.starts_with("Value,Footprint,Designator,Qty,Spare,Buy,akizuki Part #,akizuki Link,digikey Part #"));
        assert!(text.contains("10k,R_0805,R1 R2,10,0,10,,https://akizukidenshi.com/"));
    }

    #[test]
    fn chip_parts_get_spares_and_the_rest_do_not() {
        let l = lines(&board());
        let by = |v: &str| l.iter().find(|x| x.value == v).unwrap();
        // 2 chip resistors on 1 board: the minimum of 2 spares; on 30 boards (60 pieces): a tenth = 6
        assert_eq!((by("10k").spare(1), by("10k").spare(30)), (2, 6));
        // an IC in SOT-23 (not a chip passive) gets none, however many boards
        assert_eq!(by("LM358").spare(10), 0);
        let text = purchase_csv(&board(), 1, true);
        assert!(text.contains("10k,R_0805,R1 R2,2,2,4,"), "{text}");
        assert!(text.contains("LM358,SOT-23,U1,1,0,1,"), "{text}");
        for (f, chip) in [("R_0603", true), ("C_0805", true), ("LED_0805", true), ("L_1210", true), ("SOT-23", false), ("R_Axial_10.16", false), ("PinHeader_1x2_P2.54mm", false), ("CP_Radial_D5_P2.0", false)] {
            assert_eq!(is_chip(f), chip, "{f}");
        }
    }
}
