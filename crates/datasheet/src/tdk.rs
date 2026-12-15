//! TDK's multilayer ceramic capacitor catalogs ("Commercial grade, general (Up to 75V) C series",
//! `mlcc_commercial_general_en.pdf`): the "Capacitance range table" pages list every catalog number, printed in blue
//! when it is made and in grey when it is not recommended for new designs (NRND), beside the thickness of its row; the
//! "Dimensions" table gives each size's length and width. A catalog number says the rest: `C1608X7R1H104K080AA` is
//! 1608, X7R, 50 V, 100 nF, ±10 %, 0.80 mm thick (`ccad mlcc`).

use crate::Datasheet;
use crate::text::Word;

/// One catalog number of the tables.
#[derive(Clone, Debug, PartialEq)]
pub struct CatalogPart {
    pub part: String,
    /// From 0.
    pub page: usize,
    /// Printed in blue (made), not grey (NRND).
    pub current: bool,
    /// The thickness cell of its row ("0.80±0.10", "1.60+0.30,-0.10"); "" when none is near.
    pub thickness: String,
    pub decoded: Decoded,
}

/// What a catalog number says.
#[derive(Clone, Debug, PartialEq)]
pub struct Decoded {
    /// The JIS size code ("1608").
    pub size: String,
    /// "X7R", "C0G"
    pub diel: String,
    pub volts: f64,
    pub cap_pf: f64,
    /// The tolerance letter ('K').
    pub tol: char,
    /// The nominal thickness in mm from the code (080 → 0.80).
    pub thickness_mm: f64,
}

/// A catalog's numbers and its sizes' length and width.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Catalog {
    pub parts: Vec<CatalogPart>,
    /// The JIS size code, length and width as printed ("1608", "1.60±0.10", "0.80±0.10").
    pub dims: Vec<(String, String, String)>,
}

/// The rated voltage of a voltage code ("1H" → 50 V).
pub fn volts_of(code: &str) -> Option<f64> {
    Some(match code {
        "0E" => 2.5,
        "0G" => 4.0,
        "0J" => 6.3,
        "1A" => 10.0,
        "1C" => 16.0,
        "1E" => 25.0,
        "1V" => 35.0,
        "1H" => 50.0,
        "1N" => 75.0,
        "2A" => 100.0,
        "2E" => 250.0,
        "2W" => 450.0,
        "2J" => 630.0,
        _ => return None,
    })
}

/// The tolerance a letter stands for ("±10%", "±0.5pF").
pub fn tolerance_of(letter: char) -> Option<&'static str> {
    Some(match letter {
        'B' => "±0.1pF",
        'C' => "±0.25pF",
        'D' => "±0.5pF",
        'F' => "±1%",
        'G' => "±2%",
        'J' => "±5%",
        'K' => "±10%",
        'M' => "±20%",
        _ => return None,
    })
}

/// Reads a catalog number: `C` + 4 digits of size + 3 of temperature characteristic + 2 of voltage + 3 of capacitance
/// (2 figures and the number of zeros in pF; `R` for the point) + the tolerance letter + 3 digits of thickness
/// (1/100 mm) + 2 letters (TDK's own).
pub fn decode(part: &str) -> Option<Decoded> {
    let b = part.as_bytes();
    if b.len() != 19 || b[0] != b'C' || !part.is_ascii() {
        return None;
    }
    let size = &part[1..5];
    let diel = &part[5..8];
    let cap = &part[10..13];
    let tol = b[13] as char;
    let thick = &part[14..17];
    let digits = |s: &str| s.bytes().all(|c| c.is_ascii_digit());
    if !digits(size) || !digits(thick) || !b[17].is_ascii_uppercase() || !b[18].is_ascii_uppercase() || !diel.bytes().all(|c| c.is_ascii_alphanumeric()) {
        return None;
    }
    let cap_pf = if let Some(i) = cap.find('R') {
        cap.replacen('R', ".", 1).parse::<f64>().ok().filter(|_| i < 2)?
    } else if digits(cap) {
        cap[..2].parse::<f64>().ok()? * 10f64.powi(cap[2..].parse::<i32>().ok()?)
    } else {
        return None;
    };
    Some(Decoded { size: size.into(), diel: diel.into(), volts: volts_of(&part[8..10])?, cap_pf, tol, thickness_mm: thick.parse::<f64>().ok()? / 100.0 })
}

/// A thickness cell: its nominal value ("0.80±0.10" → 0.80, "1.60+0.30,-0.10" → 1.60).
fn thickness_cell(s: &str) -> Option<f64> {
    let (n, rest) = s.split_at(s.find(['±', '+'])?);
    let ok = rest.starts_with('±') && rest[2..].parse::<f64>().is_ok() || rest.starts_with('+') && rest.contains(",-");
    n.parse::<f64>().ok().filter(|_| ok && n.len() == 4)
}

/// A colour is grey when its red, green and blue are within 40 of each other (TDK prints NRND numbers in 50 % grey,
/// the others in blue 0, 112, 192).
fn grey(c: [u8; 3]) -> bool {
    let (lo, hi) = (c.iter().min().copied().unwrap_or(0), c.iter().max().copied().unwrap_or(0));
    hi - lo <= 40
}

/// Every catalog number of the document's pages, top to bottom and left to right on each page, with its colour and the
/// thickness cell of its row (the cell of the same nominal thickness nearest it up or down, left of the numbers), and
/// the dimensions table's length and width of each size.
pub fn read(ds: &Datasheet) -> Catalog {
    let mut out = Catalog::default();
    for page in 0..ds.page_count() {
        let words = ds.text_words(page);
        let mid = |w: &Word| (w.rect.y0 + w.rect.y1) / 2.0;
        // the dimensions table: "C1608 1.60±0.10 0.80±0.10 0.80±0.10 …"
        for w in words {
            let code = w.text.strip_prefix('C').filter(|c| c.len() == 4 && c.bytes().all(|b| b.is_ascii_digit()));
            let Some(code) = code else { continue };
            let mut line: Vec<&Word> = words.iter().filter(|o| o.rect.x0 > w.rect.x1 && (mid(o) - mid(w)).abs() < 2.0).collect();
            line.sort_by(|a, b| a.rect.x0.total_cmp(&b.rect.x0));
            let dims: Vec<&str> = line.iter().take(2).map(|o| o.text.as_str()).filter(|t| t.contains('±') && t.split('±').all(|x| x.parse::<f64>().is_ok())).collect();
            if dims.len() == 2 && !out.dims.iter().any(|d| d.0 == code) {
                out.dims.push((code.into(), dims[0].into(), dims[1].into()));
            }
        }
        let cells: Vec<(f64, f32, &str)> = words.iter().filter_map(|w| thickness_cell(&w.text).map(|n| (n, mid(w), w.text.as_str()))).collect();
        let mut found: Vec<(&Word, Decoded)> = words.iter().filter_map(|w| decode(&w.text).map(|d| (w, d))).collect();
        found.sort_by(|a, b| a.0.rect.y0.total_cmp(&b.0.rect.y0).then(a.0.rect.x0.total_cmp(&b.0.rect.x0)));
        for (w, d) in found {
            let thickness = cells
                .iter()
                .filter(|c| (c.0 - d.thickness_mm).abs() < 1e-6)
                .min_by(|a, b| (a.1 - mid(w)).abs().total_cmp(&(b.1 - mid(w)).abs()))
                .map_or(String::new(), |c| c.2.to_string());
            out.parts.push(CatalogPart { part: w.text.clone(), page, current: !grey(w.color), thickness, decoded: d });
        }
    }
    out
}

/// Is this one of TDK's catalogs with capacitance range tables?
pub fn is_catalog(ds: &Datasheet) -> bool {
    (0..ds.page_count().min(60)).any(|p| {
        let w = ds.text_words(p);
        w.windows(3).any(|x| x[0].text == "Capacitance" && x[1].text == "range" && x[2].text == "table") && w.iter().any(|x| decode(&x.text).is_some())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_catalog_number_says_its_size_voltage_capacitance_and_thickness() {
        let d = decode("C1608X7R1H104K080AA").unwrap();
        assert_eq!((d.size.as_str(), d.diel.as_str(), d.volts, d.cap_pf, d.tol, d.thickness_mm), ("1608", "X7R", 50.0, 1e5, 'K', 0.8));
        assert_eq!(decode("C1005C0G1H100D050BA").unwrap().cap_pf, 10.0);
        assert_eq!(decode("C0402C0G1C010C020BC").unwrap().cap_pf, 1.0);
        assert_eq!(decode("C1005C0G1H1R5C050BA").unwrap().cap_pf, 1.5);
        assert_eq!(decode("C3225X7T0E227M250AC").unwrap().volts, 2.5);
        for bad in ["C1608X7R1H104K080A", "CGA3E2NP01H100D080AA", "C1608X7R9Z104K080AA", "Capacitance"] {
            assert!(decode(bad).is_none(), "{bad}");
        }
        assert_eq!(thickness_cell("0.80±0.10"), Some(0.8));
        assert_eq!(thickness_cell("1.60+0.30,-0.10"), Some(1.6));
        assert_eq!(thickness_cell("±10%"), None);
        assert_eq!(thickness_cell("1.00±0.05±"), None);
        assert!(grey([128, 128, 128]) && !grey([0, 112, 192]) && grey([0, 0, 0]));
    }

    /// TDK's general catalog (microohm-meter/tdk_c/, not in git; skipped without it): 1851 numbers of which 385 are made,
    /// the sizes' length and width, and the thickness cells of a few rows.
    #[test]
    fn the_general_catalog_reads_its_numbers_colours_and_thicknesses() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../microohm-meter/tdk_c/mlcc_commercial_general_en.pdf");
        let Ok(ds) = Datasheet::open_file(&path) else { return };
        assert!(is_catalog(&ds));
        let c = read(&ds);
        assert_eq!((c.parts.len(), c.parts.iter().filter(|p| p.current).count()), (1851, 385));
        assert!(c.dims.contains(&("1608".into(), "1.60±0.10".into(), "0.80±0.10".into())));
        assert!(c.dims.contains(&("5750".into(), "5.70±0.40".into(), "5.00±0.40".into())));
        let find = |p: &str| c.parts.iter().find(|x| x.part == p).unwrap();
        assert!(find("C1608X7R1H104K080AA").current && !find("C1608X7R1H104M080AA").current);
        assert_eq!(find("C1608X7R1H104K080AA").thickness, "0.80±0.10");
        assert_eq!(find("C0603X7R1V473K030BC").thickness, "0.30+0.09,-0.03");
    }
}
