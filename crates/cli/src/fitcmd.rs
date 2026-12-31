//! `fit FILE.fit.json [pick=PART,..] [write] [dir=DIR]` (a family file's versions too; or a `*.isodcdc.json` series: isolated DC-DC modules): an equivalent model from data sheet readings (`part_lib::fit`). Answers the
//! `.model` card, the notes shown with it, and how far the model lands from each reading; `write` puts the model into
//! `<DIR>/<part>.part.json` (DIR defaults to the session's library) and reloads that part.

use crate::Res;
use crate::session::{obj, opt, options};
use part_lib::fit;
use serde_json::json;
use std::path::PathBuf;

impl crate::session::Session {
    pub fn fit(&mut self, args: &[String]) -> Res {
        let (words, kv) = options(args);
        let file = words.iter().find(|w| !w.eq_ignore_ascii_case("write")).ok_or("fit FILE.fit.json [write] [dir=DIR] (examples: crates/part-lib/fits/)")?;
        if file.ends_with(".isodcdc.json") {
            return self.fit_isodcdc(file, &words, &kv);
        }
        let mut specs = fit::Spec::load_all(&PathBuf::from(file.as_str()))?;
        // a family file (`variants`): every version, or those `pick=` names
        if let Some(p) = opt(&kv, "pick") {
            let want: Vec<&str> = p.split(',').map(str::trim).collect();
            let names: Vec<String> = specs.iter().map(|s| s.common().name.clone()).collect();
            specs.retain(|s| want.iter().any(|w| w.eq_ignore_ascii_case(&s.common().part) || w.eq_ignore_ascii_case(&s.common().name)));
            if specs.is_empty() {
                return Err(format!("pick={p}: その名前の版がファイルにありません (あるのは {})", names.join(", ")));
            }
        }
        let write = words.iter().any(|w| w.eq_ignore_ascii_case("write"));
        let dir = opt(&kv, "dir").map(PathBuf::from).unwrap_or_else(|| self.lib_dir.clone());
        let mut outs = Vec::new();
        for spec in &specs {
            outs.push(self.fit_one(spec, write.then_some(&dir))?);
        }
        if outs.len() == 1 {
            return Ok(obj(outs.remove(0)));
        }
        let worst = outs.iter().filter_map(|o| o["worst_error_pct"].as_f64()).fold(0.0, f64::max);
        Ok(obj(json!({"parts": outs, "count": specs.len(), "worst_error_pct": worst})))
    }

    /// One part's model from its readings; with `write`, put into `<dir>/<part>.part.json` (and the session's library reloaded).
    fn fit_one(&mut self, spec: &fit::Spec, write: Option<&PathBuf>) -> Result<serde_json::Value, String> {
        let f = fit::fit(spec)?;
        let rows: Vec<_> = f
            .rows
            .iter()
            .map(|r| {
                let mut v = json!({"item": r.item, "at": r.at, "datasheet": r.datasheet, "model": r.model, "unit": r.unit, "error_pct": (r.error_pct() * 100.0).round() / 100.0});
                if r.compare_only {
                    v["compare_only"] = json!(true);
                }
                v
            })
            .collect();
        let worst = f.rows.iter().filter(|r| !r.compare_only).map(|r| r.error_pct().abs()).fold(0.0, f64::max);
        let mut out = json!({"part": f.part, "model": f.text, "worst_error_pct": (worst * 10.0).round() / 10.0, "rows": rows, "notes": f.notes, "limits": f.limits});
        // readings that cannot be right (a graph read on the wrong lines), by physics and by the data sheet's table when the part has one
        let table = part_lib::tables::all().into_iter().find(|t| t.0 == spec.common().name).map(|t| t.1).unwrap_or_default();
        let doubts = fit::doubts::doubts(spec, &table);
        if !doubts.is_empty() {
            out["doubts"] = json!(doubts);
        }
        if let Some(dir) = write {
            let path = fit::write_part(dir, &f)?;
            if *dir == self.lib_dir
                && let Ok(def) = std::fs::read_to_string(&path).map_err(|e| e.to_string()).and_then(|t| serde_json::from_str::<part_lib::PartDef>(&t).map_err(|e| e.to_string()))
            {
                let lib = std::sync::Arc::make_mut(&mut self.lib);
                match lib.iter_mut().find(|p| p.name == def.name) {
                    Some(p) => *p = def,
                    None => lib.push(def),
                }
            }
            out["written"] = json!(path.display().to_string());
        }
        Ok(out)
    }

    /// `fit SERIES.isodcdc.json [pick=PART,...|bundle] [write] [dir=DIR]`: isolated DC-DC modules made from a selection guide
    /// (`part_lib::isodcdc`). Without `pick`, every row; `bundle`, the rows the series bundles.
    fn fit_isodcdc(&mut self, file: &str, words: &[String], kv: &[(String, String)]) -> Res {
        use part_lib::isodcdc;
        let s = isodcdc::Series::load(&PathBuf::from(file))?;
        let rows: Vec<&isodcdc::Row> = match opt(kv, "pick") {
            Some("bundle") => s.bundle_rows(),
            Some(p) => {
                let want: Vec<&str> = p.split(',').map(str::trim).collect();
                let rows: Vec<_> = s.rows.iter().filter(|r| want.iter().any(|w| w.eq_ignore_ascii_case(&r.part))).collect();
                if rows.is_empty() {
                    return Err(format!("pick={p}: シリーズの表にない型番です (表の型番: {})", s.rows.iter().map(|r| r.part.as_str()).collect::<Vec<_>>().join(", ")));
                }
                rows
            }
            None => s.rows.iter().collect(),
        };
        let write = words.iter().any(|w| w.eq_ignore_ascii_case("write"));
        let dir = opt(kv, "dir").map(PathBuf::from).unwrap_or_else(|| self.lib_dir.clone());
        let mut parts = vec![];
        for r in rows {
            let m = isodcdc::model(&s, r)?;
            let checks: Vec<_> = isodcdc::checks(&s, r, &m)?
                .into_iter()
                .map(|(item, at, ds, model, unit, aimed)| {
                    let mut v = json!({"item": item, "at": at, "datasheet": ds, "model": model, "unit": unit, "error_pct": ((model / ds - 1.0) * 1e4).round() / 100.0});
                    if !aimed {
                        v["compare_only"] = json!(true);
                    }
                    v
                })
                .collect();
            let mut out = json!({"part": r.part, "curve": m.curve, "rows": checks});
            if write {
                let p = isodcdc::make(&s, r)?;
                out["written"] = json!(isodcdc::write(&dir, &s, &p)?.display().to_string());
            }
            parts.push(out);
        }
        Ok(obj(json!({"series": s.series, "parts": parts})))
    }
}
