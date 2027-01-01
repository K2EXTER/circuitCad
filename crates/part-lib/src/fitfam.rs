//! Series whose parts each have a fitted model (`fit::fit`): the surface-mount zeners, rectifiers, switching diodes, bridges, small
//! signal transistors and MOSFETs the shops sell most. One file per data sheet in `fitfams/`: `<name>.fam.json` holds what was read
//! off it, `<name>.parts.json` the finished parts made from that.
//!
//! The readings: `family` (one row of the parts list with a drum, see `drumfam`; left out for parts that are rows of their own),
//! `base` (`fit`: a fit file's fields, `part`: the part's file without its name and model) and `variants` (one per part number: `key`
//! and `label` for the drum, `vars` for `${NAME}` in the base's texts, and the `fit` / `part` fields it changes). `wrap` puts a fitted
//! diode into a two-diode package (`Wrap`). `table` holds the data sheet's limits, which every part is measured against (`Limit`).
//!
//! Fitting a transistor takes seconds in a debug build, so the parts are not fitted when the library is read: the ignored test
//! `write_fitted_families` fits the variants whose readings changed and writes the parts, `docs/models/fitted_families.md` and the lists
//! in `docs/library/smd-bestsellers.md` and `docs/features.md`; tests keep them in step
//! (each model card is still the one its readings give).

use crate::PartDef;
use crate::drumfam::{Family, Member};
use crate::fit;
use crate::tables::Check;
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::OnceLock;

/// The family's row in the parts list (`drumfam::Family` without its members).
#[derive(Clone, Debug, Deserialize)]
pub struct Head {
    pub maker: String,
    pub series: String,
    pub kind: String,
    pub size: String,
    pub default: String,
    pub drum: String,
    pub drum_tip: String,
    pub range: String,
    pub search: String,
    /// Bundled parts with a file of their own that belong on this drum (the AMS1117's 3.3 and 5.0 V).
    #[serde(default)]
    pub also: Vec<Member>,
}

/// How a two-diode SOT-23 connects its diodes (pins 1, 2, 3).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Wrap {
    /// 1 → 3 → 2 (BAV99).
    Series,
    /// 1 → 3 and 2 → 3 (BAV70).
    CommonCathode,
    /// 3 → 1 and 3 → 2 (BAW56).
    CommonAnode,
}

impl Wrap {
    fn diodes(self) -> [(&'static str, &'static str); 2] {
        match self {
            Wrap::Series => [("p1", "p3"), ("p3", "p2")],
            Wrap::CommonCathode => [("p1", "p3"), ("p2", "p3")],
            Wrap::CommonAnode => [("p3", "p1"), ("p3", "p2")],
        }
    }
    fn says(self) -> &'static str {
        match self {
            Wrap::Series => "2 個のダイオードの直列 (ピン 1 → 3 → 2)",
            Wrap::CommonCathode => "カソードが共通の 2 個 (ピン 1・2 から 3 へ)",
            Wrap::CommonAnode => "アノードが共通の 2 個 (ピン 3 から 1・2 へ)",
        }
    }
}

/// Every bundled part of the files with its table.
pub fn tables() -> Vec<(String, Vec<Check>)> {
    FILES.iter().filter_map(|(_, t, _)| read(t).ok()).flat_map(|(_, v)| v).map(|v| (v.fit["name"].as_str().unwrap_or_default().to_string(), v.table)).collect()
}

/// One variant, the base and its own fields put together.
#[derive(Clone, Debug, Deserialize)]
pub struct Variant {
    #[serde(default)]
    pub key: f64,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub wrap: Option<Wrap>,
    pub fit: Value,
    pub part: Value,
    #[serde(default)]
    pub table: Vec<Check>,
}

/// (file name, readings, finished parts)
const FILES: &[(&str, &str, &str)] = &[
    ("bzt52c", include_str!("../fitfams/bzt52c.fam.json"), include_str!("../fitfams/bzt52c.parts.json")),
    ("rectifiers_s1", include_str!("../fitfams/rectifiers_s1.fam.json"), include_str!("../fitfams/rectifiers_s1.parts.json")),
    ("rectifiers_us1", include_str!("../fitfams/rectifiers_us1.fam.json"), include_str!("../fitfams/rectifiers_us1.parts.json")),
    ("rectifiers_es1", include_str!("../fitfams/rectifiers_es1.fam.json"), include_str!("../fitfams/rectifiers_es1.parts.json")),
    ("bridges_mbs", include_str!("../fitfams/bridges_mbs.fam.json"), include_str!("../fitfams/bridges_mbs.parts.json")),
    ("switching", include_str!("../fitfams/switching.fam.json"), include_str!("../fitfams/switching.parts.json")),
    ("bas19", include_str!("../fitfams/bas19.fam.json"), include_str!("../fitfams/bas19.parts.json")),
    ("bc846", include_str!("../fitfams/bc846.fam.json"), include_str!("../fitfams/bc846.parts.json")),
    ("bc856", include_str!("../fitfams/bc856.fam.json"), include_str!("../fitfams/bc856.parts.json")),
    ("bc817", include_str!("../fitfams/bc817.fam.json"), include_str!("../fitfams/bc817.parts.json")),
    ("bc807", include_str!("../fitfams/bc807.fam.json"), include_str!("../fitfams/bc807.parts.json")),
    ("transistors", include_str!("../fitfams/transistors.fam.json"), include_str!("../fitfams/transistors.parts.json")),
    ("mosfets", include_str!("../fitfams/mosfets.fam.json"), include_str!("../fitfams/mosfets.parts.json")),
    ("bzt52cs", include_str!("../fitfams/bzt52cs.fam.json"), include_str!("../fitfams/bzt52cs.parts.json")),
    ("bzx84c", include_str!("../fitfams/bzx84c.fam.json"), include_str!("../fitfams/bzx84c.parts.json")),
    ("smf", include_str!("../fitfams/smf.fam.json"), include_str!("../fitfams/smf.parts.json")),
    ("b5x0c", include_str!("../fitfams/b5x0c.fam.json"), include_str!("../fitfams/b5x0c.parts.json")),
    ("schottky_small", include_str!("../fitfams/schottky_small.fam.json"), include_str!("../fitfams/schottky_small.parts.json")),
    ("rectifiers_rs1", include_str!("../fitfams/rectifiers_rs1.fam.json"), include_str!("../fitfams/rectifiers_rs1.parts.json")),
    ("rectifiers_s2", include_str!("../fitfams/rectifiers_s2.fam.json"), include_str!("../fitfams/rectifiers_s2.parts.json")),
    ("bridge_mb10s", include_str!("../fitfams/bridge_mb10s.fam.json"), include_str!("../fitfams/bridge_mb10s.parts.json")),
    ("bcp56", include_str!("../fitfams/bcp56.fam.json"), include_str!("../fitfams/bcp56.parts.json")),
    ("bcp53", include_str!("../fitfams/bcp53.fam.json"), include_str!("../fitfams/bcp53.parts.json")),
    ("ss8050", include_str!("../fitfams/ss8050.fam.json"), include_str!("../fitfams/ss8050.parts.json")),
    ("mosfets2", include_str!("../fitfams/mosfets2.fam.json"), include_str!("../fitfams/mosfets2.parts.json")),
    ("led_0603", include_str!("../fitfams/led_0603.fam.json"), include_str!("../fitfams/led_0603.parts.json")),
    ("led_0805", include_str!("../fitfams/led_0805.fam.json"), include_str!("../fitfams/led_0805.parts.json")),
    ("s3", include_str!("../fitfams/s3.fam.json"), include_str!("../fitfams/s3.parts.json")),
    ("s1mfl", include_str!("../fitfams/s1mfl.fam.json"), include_str!("../fitfams/s1mfl.parts.json")),
    ("bas40", include_str!("../fitfams/bas40.fam.json"), include_str!("../fitfams/bas40.parts.json")),
    ("bridge_abs10a", include_str!("../fitfams/bridge_abs10a.fam.json"), include_str!("../fitfams/bridge_abs10a.parts.json")),
    ("mm3z", include_str!("../fitfams/mm3z.fam.json"), include_str!("../fitfams/mm3z.parts.json")),
    ("mm5z", include_str!("../fitfams/mm5z.fam.json"), include_str!("../fitfams/mm5z.parts.json")),
    ("esd", include_str!("../fitfams/esd.fam.json"), include_str!("../fitfams/esd.parts.json")),
    ("esd_bi", include_str!("../fitfams/esd_bi.fam.json"), include_str!("../fitfams/esd_bi.parts.json")),
    ("sm712", include_str!("../fitfams/sm712.fam.json"), include_str!("../fitfams/sm712.parts.json")),
    ("mmbta92", include_str!("../fitfams/mmbta92.fam.json"), include_str!("../fitfams/mmbta92.parts.json")),
    ("ss9012", include_str!("../fitfams/ss9012.fam.json"), include_str!("../fitfams/ss9012.parts.json")),
    ("ams1117", include_str!("../fitfams/ams1117.fam.json"), include_str!("../fitfams/ams1117.parts.json")),
    ("ncp1117", include_str!("../fitfams/ncp1117.fam.json"), include_str!("../fitfams/ncp1117.parts.json")),
    ("ap2112", include_str!("../fitfams/ap2112.fam.json"), include_str!("../fitfams/ap2112.parts.json")),
    ("mc78l", include_str!("../fitfams/mc78l.fam.json"), include_str!("../fitfams/mc78l.parts.json")),
    ("mc78l_sot89", include_str!("../fitfams/mc78l_sot89.fam.json"), include_str!("../fitfams/mc78l_sot89.parts.json")),
    ("mc78m", include_str!("../fitfams/mc78m.fam.json"), include_str!("../fitfams/mc78m.parts.json")),
    ("ld1117v", include_str!("../fitfams/ld1117v.fam.json"), include_str!("../fitfams/ld1117v.parts.json")),
    ("ld1117s", include_str!("../fitfams/ld1117s.fam.json"), include_str!("../fitfams/ld1117s.parts.json")),
    ("bzx55c", include_str!("../fitfams/bzx55c.fam.json"), include_str!("../fitfams/bzx55c.parts.json")),
    ("sb5x0", include_str!("../fitfams/sb5x0.fam.json"), include_str!("../fitfams/sb5x0.parts.json")),
    ("tip31", include_str!("../fitfams/tip31.fam.json"), include_str!("../fitfams/tip31.parts.json")),
    ("tip32", include_str!("../fitfams/tip32.fam.json"), include_str!("../fitfams/tip32.parts.json")),
    ("tip41", include_str!("../fitfams/tip41.fam.json"), include_str!("../fitfams/tip41.parts.json")),
    ("tip42", include_str!("../fitfams/tip42.fam.json"), include_str!("../fitfams/tip42.parts.json")),
    ("led_3mm", include_str!("../fitfams/led_3mm.fam.json"), include_str!("../fitfams/led_3mm.parts.json")),
    ("s5", include_str!("../fitfams/s5.fam.json"), include_str!("../fitfams/s5.parts.json")),
    ("ss510", include_str!("../fitfams/ss510.fam.json"), include_str!("../fitfams/ss510.parts.json")),
    ("gbu8", include_str!("../fitfams/gbu8.fam.json"), include_str!("../fitfams/gbu8.parts.json")),
    ("bcx5x", include_str!("../fitfams/bcx5x.fam.json"), include_str!("../fitfams/bcx5x.parts.json")),
    ("th_bjt", include_str!("../fitfams/th_bjt.fam.json"), include_str!("../fitfams/th_bjt.parts.json")),
    ("bs170", include_str!("../fitfams/bs170.fam.json"), include_str!("../fitfams/bs170.parts.json")),
    ("ir_led", include_str!("../fitfams/ir_led.fam.json"), include_str!("../fitfams/ir_led.parts.json")),
    ("mosfets_to220", include_str!("../fitfams/mosfets_to220.fam.json"), include_str!("../fitfams/mosfets_to220.parts.json")),
    ("uf540x", include_str!("../fitfams/uf540x.fam.json"), include_str!("../fitfams/uf540x.parts.json")),
    ("1n53xxb", include_str!("../fitfams/1n53xxb.fam.json"), include_str!("../fitfams/1n53xxb.parts.json")),
    ("sb1x0", include_str!("../fitfams/sb1x0.fam.json"), include_str!("../fitfams/sb1x0.parts.json")),
    ("mbr10", include_str!("../fitfams/mbr10.fam.json"), include_str!("../fitfams/mbr10.parts.json")),
    ("mbr20ct", include_str!("../fitfams/mbr20ct.fam.json"), include_str!("../fitfams/mbr20ct.parts.json")),
    ("mur1", include_str!("../fitfams/mur1.fam.json"), include_str!("../fitfams/mur1.parts.json")),
    ("mur4", include_str!("../fitfams/mur4.fam.json"), include_str!("../fitfams/mur4.parts.json")),
    ("mur8", include_str!("../fitfams/mur8.fam.json"), include_str!("../fitfams/mur8.parts.json")),
    ("mur16ct", include_str!("../fitfams/mur16ct.fam.json"), include_str!("../fitfams/mur16ct.parts.json")),
    ("bridge_26mb", include_str!("../fitfams/bridge_26mb.fam.json"), include_str!("../fitfams/bridge_26mb.parts.json")),
    ("bridge_36mb", include_str!("../fitfams/bridge_36mb.fam.json"), include_str!("../fitfams/bridge_36mb.parts.json")),
    ("mc78xx", include_str!("../fitfams/mc78xx.fam.json"), include_str!("../fitfams/mc78xx.parts.json")),
    ("mcp1700", include_str!("../fitfams/mcp1700.fam.json"), include_str!("../fitfams/mcp1700.parts.json")),
    ("mcp1700_to92", include_str!("../fitfams/mcp1700_to92.fam.json"), include_str!("../fitfams/mcp1700_to92.parts.json")),
    ("mcp1702_to92", include_str!("../fitfams/mcp1702_to92.fam.json"), include_str!("../fitfams/mcp1702_to92.parts.json")),
    ("tlv755p", include_str!("../fitfams/tlv755p.fam.json"), include_str!("../fitfams/tlv755p.parts.json")),
];

/// The variants of a readings file, and its family's row.
pub fn read(text: &str) -> Result<(Option<Head>, Vec<Variant>), String> {
    let v: Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
    let head = v.get("family").map(|f| serde_json::from_value(f.clone())).transpose().map_err(|e| format!("family: {e}"))?;
    let variants = fit::family_specs(&v)?.into_iter().map(|s| serde_json::from_value(s).map_err(|e| e.to_string())).collect::<Result<_, _>>()?;
    Ok((head, variants))
}

/// The file's name and each of its variants, of every file.
#[cfg(test)]
pub(crate) fn every_variant() -> Vec<(&'static str, Variant)> {
    FILES.iter().flat_map(|(f, t, _)| read(t).unwrap_or_else(|e| panic!("{f}: {e}")).1.into_iter().map(move |v| (*f, v))).collect()
}

/// A diode whose forward curve is flatter than a junction's is fitted with a saturation current that leaks past the table's reverse
/// current: then it is held at 0.8 of the table's, and N and RS follow (`is_max`, as a readings file may say itself).
fn hold_leak(spec: &mut fit::Spec, table: &[Check]) -> Result<(), String> {
    let fit::Spec::Diode(d) = spec else { return Ok(()) };
    let max = table.iter().filter_map(|c| match c.limit { crate::tables::Limit::Ir { max, .. } => Some(c.allow.unwrap_or(max)), _ => None }).fold(f64::MAX, f64::min);
    if d.is_max.is_some() || d.zener.is_some() || max == f64::MAX {
        return Ok(());
    }
    // (a bridge's pins also see the leak of the two diodes in series on the other way round)
    let share = if d.bridge { 0.75 } else { 1.0 };
    let f = fit::fit(&fit::Spec::Diode(d.clone()))?;
    if f.saturation_current().is_some_and(|is| is > share * max) {
        d.is_max = Some(0.8 * share * max);
    }
    Ok(())
}

/// The model fitted to a variant's readings, its card put into the two-diode package when it is one.
pub fn fitted(v: &Variant) -> Result<fit::Fitted, String> {
    let name = v.fit["name"].as_str().unwrap_or("?").to_string();
    let mut spec = v.fit.clone();
    spec["part"] = json!(name);
    let mut spec: fit::Spec = serde_json::from_value(spec).map_err(|e| format!("{name}: {e}"))?;
    hold_leak(&mut spec, &v.table)?;
    let mut f = fit::fit(&spec).map_err(|e| format!("{name}: {e}"))?;
    for l in &mut f.limits {
        // the comparison of these parts is in one table of its own
        for old in ["docs/models/diodes.md", "docs/models/transistors.md", "docs/models/regulators.md"] {
            *l = l.replace(old, "docs/models/fitted_families.md");
        }
    }
    if let Some(w) = v.wrap {
        let card = f.text.split_once(" D(").map_or_else(|| f.text.clone(), |(_, rest)| format!(".model DE D({rest}"));
        let [(a, b), (c, d)] = w.diodes();
        f.text = format!(".subckt {name} p1 p2 p3\nD1 {a} {b} DE\nD2 {c} {d} DE\n{card}\n.ends {name}");
        f.limits.insert(1, format!("中は{}です。データシートの値は 1 個あたりで、2 個は同じモデル (個体差なし、互いの熱も入りません)。", w.says()));
    }
    Ok(f)
}

/// The safe operating areas read off the data sheets' graphs, by the part's name (`fitfams/soa.json`; a graph serves a whole series).
fn soa() -> &'static std::collections::HashMap<String, sch_core::soa::SoaRating> {
    static S: OnceLock<std::collections::HashMap<String, sch_core::soa::SoaRating>> = OnceLock::new();
    S.get_or_init(|| serde_json::from_str(include_str!("../fitfams/soa.json")).expect("fitfams/soa.json"))
}

/// The finished part of a variant.
pub fn make(v: &Variant) -> Result<PartDef, String> {
    let f = fitted(v)?;
    let mut p = v.part.clone();
    p["name"] = v.fit["name"].clone();
    p["datasheet"] = json!(f.url);
    p["sim"]["name"] = v.fit["name"].clone();
    // a MOSFET without a body diode or tempcos is a bare `.model` card, not a subcircuit
    if f.text.starts_with(".model") {
        p["sim"]["kind"] = json!("model");
    }
    p["sim"]["text"] = json!(f.text);
    p["sim"]["limits"] = json!(f.limits);
    p["sim"]["origin"] = json!({"kind": "equivalent", "source": f.source});
    let mut p: PartDef = serde_json::from_value(p).map_err(|e| format!("{}: {e}", f.part))?;
    if let Some(s) = soa().get(&p.name) {
        p.ratings.get_or_insert_default().soa = Some(s.clone());
    }
    Ok(p)
}

/// Every part of the bundled files (read once).
pub fn bundled_parts() -> &'static [PartDef] {
    static PARTS: OnceLock<Vec<PartDef>> = OnceLock::new();
    PARTS.get_or_init(|| FILES.iter().filter_map(|(_, _, parts)| serde_json::from_str::<Vec<PartDef>>(parts).ok()).flatten().collect())
}

/// The files with a family as rows of the parts list.
pub fn families() -> Vec<Family> {
    FILES
        .iter()
        .filter_map(|(_, text, _)| {
            let (head, variants) = read(text).ok()?;
            let h = head?;
            let members = variants
                .iter()
                .map(|v| {
                    let name = v.fit["name"].as_str().unwrap_or_default().to_string();
                    (Member { name: name.clone(), key: v.key, label: v.label.clone() }, name)
                })
                .chain(h.also.iter().map(|m| (m.clone(), m.name.clone())))
                .collect();
            let (members, _) = crate::drumfam::order(members);
            // made once (`drumfam::families`), so what the drum's fixed texts leak is their own length
            let fixed = |s: String| -> &'static str { Box::leak(s.into_boxed_str()) };
            Some(Family { maker: h.maker, series: h.series, kind: h.kind, size: h.size, default: h.default, members, drum: fixed(h.drum), drum_tip: fixed(h.drum_tip), range: h.range, search: fixed(h.search) })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn dir() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
    }

    fn all() -> Vec<(&'static str, Variant)> {
        FILES.iter().flat_map(|(n, t, _)| read(t).unwrap_or_else(|e| panic!("{n}: {e}")).1.into_iter().map(move |v| (*n, v))).collect()
    }

    /// FNV-1a, the line ends as git may have changed them left out.
    fn hash(texts: &[&str]) -> String {
        let h = texts.iter().flat_map(|t| t.bytes()).filter(|b| *b != b'\r').fold(0xcbf29ce484222325u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x100000001b3));
        format!("{h:016x}")
    }

    /// What each file's parts were fitted from (`fitfams/fitted.tsv`): the readings' hash, and first the fitting code's.
    fn stamps() -> std::collections::HashMap<String, String> {
        let text = std::fs::read_to_string(dir().join("fitfams/fitted.tsv")).unwrap_or_default();
        text.lines().filter_map(|l| l.split_once('\t')).map(|(a, b)| (a.to_string(), b.trim().to_string())).collect()
    }

    /// The code the parts depend on: the fits, and how a readings file becomes a part (this file down to its tests, without the
    /// list of files).
    fn code_hash() -> String {
        let mut files: Vec<PathBuf> = std::fs::read_dir(dir().join("src/fit")).unwrap().map(|e| e.unwrap().path()).filter(|p| p.extension().is_some_and(|e| e == "rs") && p.file_stem().is_some_and(|s| s != "tests")).collect();
        files.sort();
        let mut texts: Vec<String> = files.iter().map(|p| std::fs::read_to_string(p).unwrap()).collect();
        let me = std::fs::read_to_string(dir().join("src/fitfam.rs")).unwrap();
        texts.push(me.split("mod tests {").next().unwrap().lines().filter(|l| !l.contains("include_str!(")).collect::<Vec<_>>().join("\n"));
        hash(&texts.iter().map(String::as_str).collect::<Vec<_>>())
    }

    /// Fits the files whose readings changed (all of them when the fitting code did, or with FITFAM_ALL=1), and writes their parts, the
    /// table of how far each model is from its readings, and the parts' lists in the docs.
    #[test]
    #[ignore = "writes crates/part-lib/fitfams/*.parts.json, docs/models/fitted_families.md and the lists in docs/"]
    fn write_fitted_families() {
        let old = stamps();
        let code = code_hash();
        let all = std::env::var("FITFAM_ALL").is_ok() || old.get("(code)") != Some(&code);
        let path = dir().join("../../docs/models/fitted_families.md");
        let was = std::fs::read_to_string(&path).unwrap_or_default().replace("\r\n", "\n");
        let sections: std::collections::HashMap<&str, &str> = was.split("\n## ").skip(1).filter_map(|s| s.split_once('\n')).collect();
        let mut stamp = format!("(code)\t{code}\n");
        let mut md = String::from("# データシートごとに当てはめたシリーズの部品 (`part-lib/fitfam.rs`)\n\n`cargo test --release -p part-lib write_fitted_families -- --ignored` が書く。読みは `crates/part-lib/fitfams/*.fam.json`。ずれは、読んだ点に対するモデルの差の最大 (電圧は mV、ほかは %)。「比べるだけ」の値 (当てはめに使わない) は入れていない。\n");
        let mut names = vec![];
        for (name, text, _) in FILES {
            let mine = hash(&[text]);
            stamp += &format!("{name}\t{mine}\n");
            let (_, variants) = read(text).unwrap_or_else(|e| panic!("{name}: {e}"));
            names.push(variants.iter().map(|v| v.fit["name"].as_str().unwrap().to_string()).collect::<Vec<_>>());
            if let (false, Some(s)) = (all || old.get(*name) != Some(&mine), sections.get(name)) {
                md += &format!("\n## {name}\n{s}");
                if !md.ends_with('\n') {
                    md.push('\n');
                }
                continue;
            }
            println!("fitting {name}");
            let made: Vec<(PartDef, fit::Fitted)> = std::thread::scope(|s| {
                let hs: Vec<_> = variants.iter().map(|v| s.spawn(move || (make(v).unwrap(), fitted(v).unwrap()))).collect();
                hs.into_iter().map(|h| h.join().unwrap()).collect()
            });
            let parts: Vec<&PartDef> = made.iter().map(|m| &m.0).collect();
            std::fs::write(dir().join("fitfams").join(format!("{name}.parts.json")), serde_json::to_string_pretty(&parts).unwrap() + "\n").unwrap();
            md += &format!("\n## {name}\n\n出典: {}\n\n| 部品 | ずれの最大 |\n|---|---|\n", made[0].1.source);
            for (p, f) in &made {
                md += &format!("| {} | {} |\n", p.name, worst(f));
                for n in &f.notes {
                    println!("{}: {n}", p.name);
                }
            }
            for v in &variants {
                let mut s = v.fit.clone();
                s["part"] = s["name"].clone();
                for d in fit::doubts::doubts(&serde_json::from_value(s).unwrap(), &v.table) {
                    println!("★ {}: {d}", v.fit["name"].as_str().unwrap());
                }
            }
        }
        std::fs::write(path, md).unwrap();
        std::fs::write(dir().join("fitfams/fitted.tsv"), stamp).unwrap();
        for (file, text) in docs() {
            std::fs::write(file, text).unwrap();
        }
    }

    const BEGIN: &str = "<!-- fitfam.rs: ここから write_fitted_families が書く -->";
    const END: &str = "<!-- fitfam.rs: ここまで -->";

    /// The lists of these parts in the docs as they should read: docs/library/smd-bestsellers.md's table and docs/features.md's count.
    fn docs() -> Vec<(PathBuf, String)> {
        let root = dir().join("../../docs");
        let load = |f: &str| std::fs::read_to_string(root.join(f)).unwrap();
        // the pins, for a package whose numbers say nothing by themselves
        let pins = |p: &serde_json::Value| -> String {
            let mut v: Vec<(String, String)> = p["pins"].as_array().unwrap().iter().map(|q| (q["number"].as_str().unwrap().to_string(), q["name"].as_str().unwrap().to_string())).filter(|q| q.0 != q.1).collect();
            v.sort();
            if v.is_empty() { String::new() } else { format!("ピン{}。", v.iter().map(|(n, m)| format!("{n}={m}")).collect::<Vec<_>>().join(" ")) }
        };
        let mut t = String::from("| 種類 | 部品名 | パッケージ | 説明 |\n|---|---|---|---|\n");
        let mut count = 0;
        for (name, text, _) in FILES {
            let (head, variants) = read(text).unwrap_or_else(|e| panic!("{name}: {e}"));
            count += variants.len();
            let who = |v: &Variant| v.fit["name"].as_str().unwrap().to_string();
            match head {
                Some(h) => {
                    let mut all: Vec<&Variant> = variants.iter().collect();
                    all.sort_by(|a, b| a.key.total_cmp(&b.key));
                    let also = if h.also.is_empty() { String::new() } else { format!("。{} も同じドラム", h.also.iter().map(|m| m.name.as_str()).collect::<Vec<_>>().join("・")) };
                    t += &format!("| {} | {} 〜 {} ({} 個) | {} | {}。{}{also}。{} |\n", h.kind, who(all[0]), who(all[all.len() - 1]), all.len(), h.size, h.maker, h.range, pins(&variants[0].part));
                }
                None => {
                    for v in &variants {
                        // the description's first sentence without what is in brackets (the package, the pins)
                        let mut deep = 0;
                        let first = v.part["description"].as_str().unwrap().split('。').next().unwrap();
                        let d: String = first.chars().filter(|c| {
                            deep += i32::from(*c == '(');
                            let out = deep == 0;
                            deep -= i32::from(*c == ')');
                            out
                        }).collect();
                        let d = d.replace("  ", " ").replace(" を", "を").trim().to_string();
                        let package = v.part["footprint_name"].as_str().unwrap();
                        let package = package.strip_prefix("D_").unwrap_or(package).split('_').next().unwrap();
                        t += &format!("| {} | {} | {} | {d}。{} |\n", v.part["category"].as_str().unwrap(), who(v), package, pins(&v.part));
                    }
                }
            }
        }
        let lib = load("library/smd-bestsellers.md");
        let nl = if lib.contains("\r\n") { "\r\n" } else { "\n" };
        let (a, rest) = lib.split_once(BEGIN).expect("docs/library/smd-bestsellers.md lost its fitfam.rs mark");
        let (_, b) = rest.split_once(END).expect("docs/library/smd-bestsellers.md lost its second fitfam.rs mark");
        let lib = format!("{a}{BEGIN}{nl}{nl}{}{nl}{END}{b}", t.replace('\n', nl));
        // "(403 個。データシートの曲線と表から"
        let features = load("features.md");
        let at = features.find(" 個。データシートの曲線と表から").expect("docs/features.md lost its count of the fitted parts");
        let from = features[..at].rfind('(').unwrap() + 1;
        let features = format!("{}{count}{}", &features[..from], &features[at..]);
        vec![(root.join("library/smd-bestsellers.md"), lib), (root.join("features.md"), features)]
    }

    /// The docs' lists and counts are the files', and every file was fitted since its readings changed (the transistors too, which the
    /// tests do not fit again).
    #[test]
    fn the_parts_and_the_docs_are_up_to_date() {
        let old = stamps();
        for (name, text, _) in FILES {
            assert_eq!(old.get(*name), Some(&hash(&[text])), "{name}: its readings changed: cargo test -p part-lib write_fitted_families -- --ignored");
        }
        for (file, text) in docs() {
            let now = std::fs::read_to_string(&file).unwrap();
            assert!(now.replace('\r', "") == text.replace('\r', ""), "{}: write_fitted_families was not run", file.display());
        }
    }

    /// "VF 6 mV・CJ 3 %": per item, the largest distance from its readings.
    fn worst(f: &fit::Fitted) -> String {
        if f.rows.is_empty() {
            // a regulator is its table's typical values, not a fit
            return "表の代表値そのもの (`sim-core/tests_fitfam.rs` が確かめる)".into();
        }
        let mut items: Vec<(&str, f64, bool)> = vec![];
        for r in f.rows.iter().filter(|r| !r.compare_only) {
            let volt = r.unit == "V" && r.item != "VZ";
            let e = if volt { (r.model - r.datasheet).abs() * 1e3 } else { r.error_pct().abs() };
            match items.iter_mut().find(|i| i.0 == r.item) {
                Some(i) => i.1 = i.1.max(e),
                None => items.push((&r.item, e, volt)),
            }
        }
        items.iter().map(|(n, e, v)| format!("{n} {e:.1} {}", if *v { "mV" } else { "%" })).collect::<Vec<_>>().join("・")
    }

    /// The parts on file are the variants' (names, order, the fields the readings file gives), valid, and in the library once.
    #[test]
    fn the_parts_on_file_are_the_readings_files() {
        for (name, text, parts) in FILES {
            let parts: Vec<PartDef> = serde_json::from_str(parts).unwrap_or_else(|e| panic!("{name}: {e}"));
            let (_, variants) = read(text).unwrap();
            assert_eq!(parts.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), variants.iter().map(|v| v.fit["name"].as_str().unwrap()).collect::<Vec<_>>(), "{name}");
            for (p, v) in parts.iter().zip(&variants) {
                assert!(!p.has_errors(), "{}: {:?}", p.name, p.validate());
                assert!(p.footprint().unwrap().tight_pads().is_empty(), "{}", p.name);
                assert_eq!(p.description, v.part["description"].as_str().unwrap(), "{}: write_fitted_families was not run", p.name);
                assert_eq!(p.ratings.as_ref().and_then(|r| r.soa.as_ref()), soa().get(&p.name), "{}: write_fitted_families was not run", p.name);
                assert!(!v.table.is_empty(), "{}: no limits from the data sheet's table", p.name);
                assert!(v.table.iter().all(|c| c.allow.is_some() != c.because.is_empty()), "{}: `allow` and `because` go together", p.name);
                assert!(p.sim.as_ref().is_some_and(|s| s.text.contains(".model") && s.origin.is_some()), "{}", p.name);
            }
        }
        for (n, s) in soa() {
            assert_eq!(s.problem(), None, "{n}");
            assert!(bundled_parts().iter().any(|p| p.name == *n), "{n} of soa.json is no part");
        }
        let names: std::collections::HashSet<&str> = bundled_parts().iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names.len(), bundled_parts().len());
        assert!(crate::EXAMPLES.iter().all(|(k, _)| !names.contains(k.split('_').next().unwrap())), "a part is a bundled file too");
    }

    /// Whether two models are the same but for their numbers' last digits: `exp` and `ln` differ a little between Windows, Linux and
    /// macOS, and the search ends a few tenths of a per cent apart.
    fn same_card(a: &str, b: &str) -> bool {
        let words = |t: &str| t.split(|c: char| c.is_whitespace() || "=()".contains(c)).map(str::to_string).collect::<Vec<_>>();
        let (a, b) = (words(a), words(b));
        a.len() == b.len()
            && a.iter().zip(&b).all(|(x, y)| match (x.parse::<f64>(), y.parse::<f64>()) {
                (Ok(x), Ok(y)) => (x - y).abs() <= 0.02 * x.abs().max(y.abs()),
                _ => x == y,
            })
    }

    #[test]
    fn a_card_differs_by_more_than_the_last_digits_when_it_is_stale() {
        let card = ".model MCH NMOS(VTO=0.6924 KP=17.03 RD=0.04593)";
        assert!(same_card(card, ".model MCH NMOS(VTO=0.6922 KP=16.96 RD=0.04598)"));
        assert!(!same_card(card, ".model MCH NMOS(VTO=0.6922 KP=16.0 RD=0.04598)"));
        assert!(!same_card(card, ".model MCH PMOS(VTO=0.6924 KP=17.03 RD=0.04593)"));
    }

    /// The model cards on file are what the readings give. The transistors' search is slow in a debug build: two of them stand for the rest.
    #[test]
    fn the_models_on_file_are_the_fits_of_the_readings() {
        for (_, v) in all() {
            let name = v.fit["name"].as_str().unwrap();
            if v.fit["kind"] == "bjt" {
                continue;
            }
            let p = bundled_parts().iter().find(|p| p.name == name).unwrap();
            let (file, fit) = (&p.sim.as_ref().unwrap().text, fitted(&v).unwrap().text);
            assert!(same_card(file, &fit), "{name}: write_fitted_families was not run\n{file}\n{fit}");
        }
    }
}
