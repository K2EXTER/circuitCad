//! `mlcc FILE.pdf|DIR|READINGS.json [store=FILE.mlcc.json]`: Murata's "Electrical Characteristics Data" of chip multilayer ceramic
//! capacitors (`datasheet::murata`), or Taiyo Yuden's spec sheets (`datasheet::taiyo`), as rows of a series' table (`part_lib::mlcc`): the self-resonance off the |Z| curve, the
//! DC bias at 25 / 50 / 100 % of the rated voltage and the model's fit to it. Without `store` it lists the rows;
//! `store=` adds them to the table (a part number already there is replaced), keeping the E6 values, and writes it; of two
//! rows of the same size, dielectric family, voltage and capacitance it keeps the one with a bundled part file. A `.json`
//! file is a list of readings of another maker's pages (`Reading`: TDK's graphs, ESR and ESL fitted to |Z|).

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
        let usage = "mlcc FILE.pdf|DIR|READINGS.json [store=FILE.mlcc.json]";
        let path = words.first().ok_or(usage)?;
        let mut rows = vec![];
        let mut errors = vec![];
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
            // Murata's sheet, else Taiyo Yuden's spec sheet (whose charts are vectors)
            let read = datasheet::Datasheet::open_file(&f).and_then(|ds| datasheet::murata::read(&ds).or_else(|e| if ds.words(0).iter().any(|w| w.text.contains("TAIYO") || w.text.contains("Spec")) { datasheet::taiyo::read(&ds) } else { Err(e) })).and_then(|s| row_of(&s));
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
        for r in rows {
            if !mlcc::is_e6(r.cap_pf) {
                skipped += 1;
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
}
