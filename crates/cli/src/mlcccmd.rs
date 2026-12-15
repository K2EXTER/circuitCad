//! `mlcc FILE.pdf|DIR|READINGS.json [store=FILE.mlcc.json]`: Murata's "Electrical Characteristics Data" of chip multilayer ceramic
//! capacitors (`datasheet::murata`), or Taiyo Yuden's spec sheets (`datasheet::taiyo`), as rows of a series' table (`part_lib::mlcc`): the self-resonance off the |Z| curve, the
//! DC bias at 25 / 50 / 100 % of the rated voltage and the model's fit to it. Without `store` it lists the rows;
//! `store=` adds them to the table (a part number already there is replaced), keeping the E6 values, and writes it; of two
//! rows of the same size, dielectric family, voltage and capacitance it keeps the one with a bundled part file. A `.json`
//! file is a list of readings of another maker's pages (`Reading`: TDK's graphs, ESR and ESL fitted to |Z|).
//!
//! A TDK catalog with capacitance range tables (`datasheet::tdk`, the C series) gives rows without curves: its made
//! numbers (blue, not the grey NRND ones), one per size, dielectric, voltage and capacitance (tolerance K, then J, then M,
//! then the first listed), the thickness of its row and the size's length and width; ESR and ESL come from
//! `mlcc::standin`. Stored, the table's rows that the catalog no longer lists are dropped (`not_in_catalog`).

use crate::Res;
use crate::session::{obj, opt, options};
use part_lib::mlcc;
use serde_json::json;
use std::path::{Path, PathBuf};

/// A sheet as a row of the table.
pub fn row_of(s: &datasheet::murata::MlccSheet) -> Result<mlcc::Row, String> {
    let size = s.size_code.rsplit('/').next().unwrap_or("").trim().to_string();
    let (f0, z) = mlcc::self_resonance(&s.z).ok_or_else(|| format!("{}: |Z| のいちばん低い所が図の右の端です (自己共振が図の周波数より上)", s.part))?;
    if !is_class1(&s.temp_char) && s.dc_bias.len() < 20 {
        return Err(format!("{}: DC バイアスの図の線が読めません", s.part));
    }
    row(&s.part, size, &s.temp_char, s.cap, &s.tol, s.volts, s.dims.clone(), (f0, z), &s.dc_bias)
}

/// A reading of another maker's product page (TDK: the page's graphs, ESR and ESL fitted to its |Z| curve): `r_ohm` and `l_h`
/// give the row's ESR and self-resonance with the nominal capacitance, `bias` the capacitance change (%) against DC volts.
pub struct Reading {
    pub part: String,
    pub size: String,
    pub diel: String,
    pub cap_pf: f64,
    pub tol: String,
    pub volts: f64,
    pub dims: [String; 3],
    pub r_ohm: f64,
    pub l_h: f64,
    pub bias: Vec<(f64, f64)>,
}

impl Reading {
    /// One reading of the file (`{"part", "size", "diel", "cap_pf", "tol", "volts", "dims": [l, w, t], "r_ohm", "l_h", "bias": [[V, %], …]}`).
    pub fn from_json(v: &serde_json::Value) -> Result<Reading, String> {
        let part = v["part"].as_str().unwrap_or("?").to_string();
        let s = |k: &str| v[k].as_str().map(str::to_string).ok_or_else(|| format!("{part}: {k} がありません"));
        let n = |k: &str| v[k].as_f64().ok_or_else(|| format!("{part}: {k} がありません"));
        let dims: Vec<String> = v["dims"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect()).unwrap_or_default();
        let dims: [String; 3] = dims.try_into().map_err(|_| format!("{part}: dims は 3 つ"))?;
        let bias = v["bias"].as_array().map(|a| a.iter().filter_map(|p| Some((p[0].as_f64()?, p[1].as_f64()?))).collect()).unwrap_or_default();
        Ok(Reading { size: s("size")?, diel: s("diel")?, cap_pf: n("cap_pf")?, tol: s("tol")?, volts: n("volts")?, dims, r_ohm: n("r_ohm")?, l_h: n("l_h")?, bias, part })
    }
}

/// A reading as a row of the table.
pub fn row_of_reading(x: &Reading) -> Result<mlcc::Row, String> {
    let c = x.cap_pf * 1e-12;
    let f0 = 1.0 / (2.0 * std::f64::consts::PI * (x.l_h * c).sqrt());
    if !is_class1(&x.diel) && x.bias.len() < 5 {
        return Err(format!("{}: DC バイアスの点がありません", x.part));
    }
    row(&x.part, x.size.clone(), &x.diel, c, &x.tol, x.volts, x.dims.clone(), (f0, x.r_ohm), &x.bias)
}

/// The EIA code of a JIS size code ("1608" → "0603").
fn eia(jis: &str) -> Option<&'static str> {
    Some(match jis {
        "0402" => "01005",
        "0603" => "0201",
        "1005" => "0402",
        "1608" => "0603",
        "2012" => "0805",
        "3216" => "1206",
        "3225" => "1210",
        "4532" => "1812",
        "5750" => "2220",
        _ => return None,
    })
}

/// A TDK catalog's made numbers as rows of the table: one per size, dielectric, voltage and E6 capacitance (tolerance K,
/// then J, then M, then the first listed), without |Z| (the stand-in of `mlcc::standin`). Numbers without a thickness
/// cell or a size in the dimensions table are errors.
pub fn rows_of_catalog(c: &datasheet::tdk::Catalog) -> (Vec<mlcc::Row>, Vec<String>) {
    let mut best: Vec<(usize, mlcc::Row)> = vec![];
    let mut errors = vec![];
    for p in c.parts.iter().filter(|p| p.current && mlcc::is_e6(p.decoded.cap_pf)) {
        let d = &p.decoded;
        let (Some(size), Some(tol), Some(dims)) = (eia(&d.size), datasheet::tdk::tolerance_of(d.tol), c.dims.iter().find(|x| x.0 == d.size)) else {
            errors.push(format!("{}: 大きさ・許容差か、寸法の表の大きさ C{} が読めません", p.part, d.size));
            continue;
        };
        if p.thickness.is_empty() {
            errors.push(format!("{}: 厚さの欄が見つかりません ({} ページ)", p.part, p.page + 1));
            continue;
        }
        let rank = "KJM".find(d.tol).unwrap_or(3);
        let row = mlcc::Row { part: p.part.clone(), size: size.into(), diel: d.diel.clone(), cap_pf: d.cap_pf, tol: tol.into(), volts: d.volts, dims: [dims.1.clone(), dims.2.clone(), p.thickness.replace(",-", "/-")], ..Default::default() };
        let same = |x: &mlcc::Row| x.size == row.size && x.diel == row.diel && x.volts == row.volts && x.cap_pf == row.cap_pf;
        match best.iter_mut().find(|(_, x)| same(x)) {
            Some(b) if rank < b.0 => *b = (rank, row),
            Some(_) => {}
            None => best.push((rank, row)),
        }
    }
    (best.into_iter().map(|b| b.1).collect(), errors)
}

/// The temperature compensating dielectrics (no DC bias).
fn is_class1(diel: &str) -> bool {
    matches!(diel, "C0G" | "CH" | "COG" | "NP0")
}

#[allow(clippy::too_many_arguments)]
fn row(part: &str, size: String, diel: &str, cap: f64, tol: &str, volts: f64, dims: [String; 3], (f0, z): (f64, f64), dc_bias: &[(f64, f64)]) -> Result<mlcc::Row, String> {
    let cap_pf = three(cap * 1e12);
    let (bias_pct, bias_fit) = if !is_class1(diel) {
        let at = |k: f64| mlcc::bias_at(dc_bias, volts * k).map(|x| format!("{x:.1}").parse().unwrap_or(x)).unwrap_or(f64::NAN);
        let fit = mlcc::fit_bias_best(dc_bias, volts);
        let short = |x: f64, d: usize| format!("{x:.d$}").parse().unwrap_or(x);
        let mut f = vec![short(fit[0], 3), three(fit[1]), short(fit[2], 1)];
        if fit.len() == 5 {
            f.extend([short(fit[3], 3), three(fit[4])]);
        }
        (vec![at(0.25), at(0.5), at(1.0)], f)
    } else {
        (vec![], vec![])
    };
    Ok(mlcc::Row {
        part: part.to_string(),
        size,
        diel: diel.to_string(),
        cap_pf,
        tol: tol.to_string(),
        volts,
        dims,
        z_min_mohm: three(z * 1e3),
        f0_mhz: three(f0 / 1e6),
        bias_pct,
        bias_fit,
    })
}

/// Three significant figures (through the text, so the number is written short).
fn three(x: f64) -> f64 {
    format!("{x:.2e}").parse().unwrap_or(x)
}

/// The PDFs of a path: the file, or every `.pdf` in the folder.
fn pdfs(p: &Path) -> Result<Vec<PathBuf>, String> {
    if p.is_dir() {
        let mut v: Vec<PathBuf> = std::fs::read_dir(p).map_err(|e| format!("{}: {e}", p.display()))?.filter_map(|e| e.ok().map(|e| e.path())).filter(|f| f.extension().is_some_and(|x| x.eq_ignore_ascii_case("pdf"))).collect();
        v.sort();
        Ok(v)
    } else {
        Ok(vec![p.to_path_buf()])
    }
}

impl crate::session::Session {
    pub fn mlcc(&mut self, args: &[String]) -> Res {
        let (words, kv) = options(args);
        let usage = "mlcc FILE.pdf|DIR|READINGS.json|CATALOG.pdf [store=FILE.mlcc.json]";
        let path = words.first().ok_or(usage)?;
        let mut rows = vec![];
        let mut errors = vec![];
        // the part numbers read off TDK catalogs
        let mut catalog: Vec<String> = vec![];
        // a readings file of another maker's pages
        if path.to_ascii_lowercase().ends_with(".json") {
            let text = std::fs::read_to_string(path.as_str()).map_err(|e| format!("{path}: {e}"))?;
            let list: Vec<serde_json::Value> = serde_json::from_str(&text).map_err(|e| format!("{path}: {e}"))?;
            for v in &list {
                match Reading::from_json(v).and_then(|x| row_of_reading(&x)) {
                    Ok(r) => rows.push(r),
                    Err(e) => errors.push(json!({"file": v["part"], "error": e})),
                }
            }
        }
        for f in pdfs(&PathBuf::from(path.as_str()))?.into_iter().filter(|f| !f.to_string_lossy().to_ascii_lowercase().ends_with(".json")) {
            // a TDK catalog: many rows
            let ds = match datasheet::Datasheet::open_file(&f) {
                Ok(ds) => ds,
                Err(e) => {
                    errors.push(json!({"file": f.display().to_string(), "error": e}));
                    continue;
                }
            };
            if datasheet::tdk::is_catalog(&ds) {
                let (r, e) = rows_of_catalog(&datasheet::tdk::read(&ds));
                catalog.extend(r.iter().map(|x| x.part.clone()));
                rows.extend(r);
                errors.extend(e.into_iter().map(|e| json!({"file": f.display().to_string(), "error": e})));
                continue;
            }
            // Murata's sheet, else Taiyo Yuden's spec sheet (whose charts are vectors)
            let read = datasheet::murata::read(&ds).or_else(|e| if ds.words(0).iter().any(|w| w.text.contains("TAIYO") || w.text.contains("Spec")) { datasheet::taiyo::read(&ds) } else { Err(e) }).and_then(|s| row_of(&s));
            match read {
                Ok(r) => rows.push(r),
                Err(e) => errors.push(json!({"file": f.display().to_string(), "error": e})),
            }
        }
        let mut out = json!({"read": rows.len(), "errors": errors});
        let Some(store) = opt(&kv, "store") else {
            out["rows"] = json!(rows);
            return Ok(obj(out));
        };
        let file = PathBuf::from(store);
        let text = std::fs::read_to_string(&file).map_err(|e| format!("{store}: {e}"))?;
        let mut series: mlcc::Series = serde_json::from_str(&text).map_err(|e| format!("{store}: {e}"))?;
        let mut not_made = vec![];
        let mut skipped = 0;
        let mut no_size = 0;
        for r in rows {
            if !mlcc::is_e6(r.cap_pf) {
                skipped += 1;
                continue;
            }
            // a catalog's sizes the table has no land for (TDK's 0201 and 01005)
            if catalog.contains(&r.part) && series.size(&r.size).is_none() {
                no_size += 1;
                continue;
            }
            if let Err(e) = mlcc::make_row(&series, &r) {
                not_made.push(e);
                continue;
            }
            series.rows.retain(|x| x.part != r.part);
            series.rows.push(r);
        }
        // the same size, dielectric family, voltage and capacitance twice (a thickness code apart): the bundled file's part number
        let files: Vec<String> = part_lib::EXAMPLES.iter().filter_map(|(_, t)| serde_json::from_str::<part_lib::PartDef>(t).ok()).map(|d| d.name).collect();
        out["twins_dropped"] = json!(series.drop_twins(|n| files.iter().any(|f| f == n)));
        // a catalog is the whole series: what it no longer lists (NRND now, or gone) leaves the table
        if !catalog.is_empty() {
            let gone: Vec<String> = series.rows.iter().filter(|r| !catalog.contains(&r.part)).map(|r| r.part.clone()).collect();
            series.rows.retain(|r| catalog.contains(&r.part));
            out["not_in_catalog"] = json!(gone);
            out["size_not_in_table"] = json!(no_size);
        }
        series.rows.sort_by(|a, b| a.diel.cmp(&b.diel).then(a.size.cmp(&b.size)).then(a.volts.total_cmp(&b.volts)).then(a.cap_pf.total_cmp(&b.cap_pf)).then(a.part.cmp(&b.part)));
        mlcc::store_rows(&file, &series.rows)?;
        out["stored"] = json!(series.rows.len());
        out["not_e6"] = json!(skipped);
        out["not_made"] = json!(not_made);
        Ok(obj(out))
    }
}

#[cfg(test)]
mod tests {
    /// GRM188R61C106MA73's sheet (microohm-meter/murata/, not in git; skipped without it or the OCR of Windows) makes the
    /// numbers of the hand-made part: ESR 5.02 mΩ at 1.93 MHz, DC bias −49 / −76 / −89 %.
    #[test]
    fn the_sheet_of_the_hand_made_grm_gives_its_numbers() {
        let f = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../microohm-meter/murata/GRM188R61C106MA73.pdf");
        let Ok(ds) = datasheet::Datasheet::open_file(&f) else { return };
        let Ok(s) = datasheet::murata::read(&ds) else { return };
        let r = super::row_of(&s).unwrap();
        assert_eq!((r.size.as_str(), r.cap_pf), ("0603", 1e7));
        assert!((r.z_min_mohm / 5.02 - 1.0).abs() < 0.25 && (r.f0_mhz / 1.93 - 1.0).abs() < 0.2, "{} mΩ {} MHz", r.z_min_mohm, r.f0_mhz);
        for (got, want) in r.bias_pct.iter().zip([-49.0, -76.0, -89.0]) {
            assert!((got - want).abs() < 3.0, "{:?}", r.bias_pct);
        }
        assert!(r.bias_fit[2] < 3.0, "{:?}", r.bias_fit);
    }

    /// A catalog's rows: the made numbers only, one per size, dielectric, voltage and capacitance with K before M (and
    /// before a J listed first), E6 only, the thickness of its row with "/-", the size's length and width; a number
    /// without a thickness cell is an error.
    #[test]
    fn a_catalog_gives_one_made_number_per_value() {
        use datasheet::tdk::{Catalog, CatalogPart, decode};
        let p = |part: &str, current: bool, thickness: &str| CatalogPart { part: part.into(), page: 0, current, thickness: thickness.into(), decoded: decode(part).unwrap() };
        let c = Catalog {
            parts: vec![
                p("C1608X7R1H104M080AA", true, "0.80±0.10"),
                p("C1608X7R1H104K080AA", true, "0.80±0.10"),
                p("C1608X7R1E104K080AA", false, "0.80±0.10"),
                p("C1608C0G1H101J080AA", true, "0.80±0.10"),
                p("C1608C0G1H101K080AA", true, "0.80±0.10"),
                p("C1608X7R1H123K080AA", true, "0.80±0.10"),
                p("C1608X5R1A106K080AC", true, "0.80+0.20,-0.10"),
                p("C1608X5R1A475K080AC", true, ""),
            ],
            dims: vec![("1608".into(), "1.60±0.10".into(), "0.80±0.10".into())],
        };
        let (rows, errors) = super::rows_of_catalog(&c);
        let parts: Vec<&str> = rows.iter().map(|r| r.part.as_str()).collect();
        assert_eq!(parts, ["C1608X7R1H104K080AA", "C1608C0G1H101K080AA", "C1608X5R1A106K080AC"]);
        let r = &rows[2];
        assert_eq!((r.size.as_str(), r.tol.as_str(), r.volts, r.cap_pf, r.z_min_mohm), ("0603", "±10%", 10.0, 1e7, 0.0));
        assert_eq!(r.dims, ["1.60±0.10".to_string(), "0.80±0.10".into(), "0.80+0.20/-0.10".into()]);
        assert!(errors.len() == 1 && errors[0].contains("C1608X5R1A475K080AC") && errors[0].contains("厚さ"), "{errors:?}");
    }
}
