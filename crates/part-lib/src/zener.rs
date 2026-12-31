//! Zener diodes made from a maker's lineup table: one row per part number (VZ at IZT, ZZT, ZZK at IZK, IR at VR, IZM;
//! read by `datasheet::lineup::zener`) and what holds for the whole series (package, power, forward voltage,
//! tolerance), written once in a `*.zener.json` (`crates/part-lib/zeners/`). The model is the part form's zener
//! (`fit::ZenerSpec`): the breakdown's slope from ZZT and ZZK, the forward side from VF.

use crate::PartDef;
use crate::fit;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::path::{Path, PathBuf};

/// What holds for the whole series (`*.zener.json`).
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Series {
    /// "Vishay"
    pub maker: String,
    /// "1N4728A〜1N4761A"
    pub series: String,
    /// The part numbers' common start ("1N47"): the series of a row.
    pub part_prefix: String,
    pub datasheet: String,
    /// The data sheet as named in the part (maker, document number, revision, date).
    pub source: String,
    pub checked: String,
    /// The power rating (W) and its condition.
    pub power_w: f64,
    pub power_note: String,
    /// The forward voltage (V, max) at its current (A).
    pub vf: Option<(f64, f64)>,
    /// The zener voltage's tolerance (± %).
    pub tol_pct: f64,
    /// The highest junction temperature (°C).
    pub tj_max: f64,
    /// Junction to air (K/W), with the leads as the power rating's condition.
    pub theta_ja: Option<f64>,
    /// The package: the file name's suffix ("DO-41"), the footprint, the lead pitch (mm), the pads' size and drill (mm).
    pub package: String,
    pub footprint: String,
    pub pitch: f64,
    pub pad: f64,
    pub drill: f64,
    /// The part numbers bundled with the program.
    pub bundle: Vec<String>,
}

/// One row of the lineup table.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Row {
    pub part: String,
    pub vz: f64,
    pub izt: Option<f64>,
    pub izk: Option<f64>,
    pub zzt: Option<f64>,
    pub zzt_typ: bool,
    pub zzk: Option<f64>,
    pub ir: Option<f64>,
    pub vr: Option<f64>,
    pub izm: Option<f64>,
}

impl Series {
    /// The bundled series' tables (`crates/part-lib/zeners/`).
    pub fn bundled() -> Vec<Series> {
        BUNDLED.iter().filter_map(|t| serde_json::from_str(t).ok()).collect()
    }

    /// The bundled series whose part numbers start like this one ("1N4735A").
    pub fn for_part(part: &str) -> Option<Series> {
        let up = part.to_ascii_uppercase();
        Series::bundled().into_iter().find(|s| !s.part_prefix.is_empty() && up.starts_with(&s.part_prefix.to_ascii_uppercase()))
    }

    pub fn load(path: &Path) -> Result<Series, String> {
        let t = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        serde_json::from_str(&t).map_err(|e| format!("{}: {e}", path.display()))
    }

    /// The part's file name without `.part.json` ("1N4735A_DO-41").
    pub fn file_stem(&self, part: &str) -> String {
        if self.package.is_empty() { part.to_string() } else { format!("{part}_{}", self.package) }
    }
}

/// Like C's "%g" for the numbers of a data sheet ("0.041", "6.2").
fn g(x: f64) -> String {
    let s = format!("{x:.6}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s.is_empty() || s == "-" { "0".into() } else { s.to_string() }
}

fn ma(a: f64) -> String {
    if a >= 1e-3 { format!("{} mA", g(a * 1e3)) } else { format!("{} µA", g(a * 1e6)) }
}

/// The model of one row (`fit::fit` of the part form's zener), with what it makes of the row.
pub fn fitted(s: &Series, r: &Row) -> Result<fit::Fitted, String> {
    let err = |what: &str| format!("{}: {what}", r.part);
    let (Some(izt), Some(zzt)) = (r.izt, r.zzt) else { return Err(err("試験電流 IZT と動抵抗 ZZT が表から読めていません")) };
    let spec = fit::ZenerSpec {
        common: fit::Common {
            part: s.file_stem(&r.part),
            name: r.part.clone(),
            source: s.source.clone(),
            url: s.datasheet.clone(),
            description: String::new(),
            read: s.checked.clone(),
            remarks: vec![],
        },
        vz: r.vz,
        izt,
        zzt,
        zzk: r.zzk.zip(r.izk),
        vf: s.vf,
        ir: r.ir.zip(r.vr),
        cj: None,
        zzt_typ: r.zzt_typ,
    };
    fit::fit(&fit::Spec::Zener(spec)).map_err(|e| err(&e))
}

/// The part for one row of the table.
pub fn make(s: &Series, r: &Row) -> Result<PartDef, String> {
    let err = |what: &str| format!("{}: {what}", r.part);
    if !(s.pitch > 0.0 && s.pad > 0.0 && s.drill > 0.0) {
        return Err(err("シリーズの表にパッドの間隔と大きさ (pitch・pad・drill) がありません"));
    }
    let f = fitted(s, r)?;
    let izt = r.izt.unwrap_or_default();
    let mut desc = format!("{} ツェナーダイオード {} V ±{} % {} W ({}、帯の側がカソード K)。逆方向で定電圧を作る。", r.part, g(r.vz), g(s.tol_pct), g(s.power_w), s.package);
    desc += &format!("{} {} のデータシートの表の値 (VZ {} V を {}、動抵抗", s.maker, s.series, g(r.vz), ma(izt));
    if let Some(z) = r.zzt {
        desc += &format!(" ZZT {} Ω{}", g(z), if r.zzt_typ { " typ" } else { "" });
    }
    if let (Some(z), Some(i)) = (r.zzk, r.izk) {
        desc += &format!("・ZZK {} Ω を {}", g(z), ma(i));
    }
    desc += &format!(") から作った等価モデル ({} に確かめた)", s.checked);
    let mut limits = vec![format!("データシートの表の値から作った等価モデルです (メーカーのモデルではありません)。出典: {}。", s.source)];
    limits.extend(f.limits.iter().cloned());
    let mut rows = vec![json!({"name": "ツェナー電圧", "value": format!("{}V ±{}%", g(r.vz), g(s.tol_pct)), "condition": format!("IZT = {}", ma(izt))})];
    if let Some(z) = r.zzt {
        rows.push(json!({"name": "ツェナーインピーダンス", "value": format!("{}Ω ({})", g(z), if r.zzt_typ { "typ" } else { "最大" }), "condition": format!("IZT = {}", ma(izt))}));
    }
    if let (Some(z), Some(i)) = (r.zzk, r.izk) {
        rows.push(json!({"name": "膝のインピーダンス", "value": format!("{}Ω (最大)", g(z)), "condition": format!("IZK = {}", ma(i))}));
    }
    if let (Some(ir), Some(vr)) = (r.ir, r.vr) {
        rows.push(json!({"name": "漏れ電流", "value": format!("{} (最大)", ma(ir)), "condition": format!("VR = {} V", g(vr))}));
    }
    if let Some((vf, i)) = s.vf {
        rows.push(json!({"name": "順方向電圧", "value": format!("{}V (最大)", g(vf)), "condition": format!("IF = {}", ma(i))}));
    }
    rows.push(json!({"name": "許容損失", "value": format!("{}W", g(s.power_w)), "condition": s.power_note}));
    let x = s.pitch / 2.0;
    let part = json!({
        "name": r.part,
        "category": "ツェナー",
        "description": desc,
        "prefix": "D",
        "glyph": "zener",
        "footprint_name": s.footprint,
        "pins": [{"number": "K", "name": "K", "side": "right"}, {"number": "A", "name": "A", "side": "left"}],
        "package": {"type": "explicit", "pads": [
            {"pin": "K", "x": -x, "y": 0.0, "shape": "rect", "w": s.pad, "h": s.pad, "drill": s.drill},
            {"pin": "A", "x": x, "y": 0.0, "shape": "circle", "w": s.pad, "drill": s.drill}
        ]},
        "sim": {
            "kind": "subckt",
            "element": "",
            "name": r.part,
            "text": f.text,
            "pins": ["A", "K"],
            "limits": limits,
            "origin": {"kind": "equivalent", "source": format!("{} {} のデータシート ({}) の表の VZ・IZT・ZZT・ZZK・IZK・VF", s.maker, s.series, s.source)}
        },
        "ratings": {
            "i_max": r.izm,
            "p_max": s.power_w,
            "t_max": s.tj_max,
            "theta_ja": s.theta_ja,
            "rows": rows
        },
        "datasheet": s.datasheet
    });
    serde_json::from_value(part).map_err(|e| err(&e.to_string()))
}

/// The part's file text, as the bundled parts are written (pretty JSON and a newline).
pub fn to_text(p: &PartDef) -> String {
    serde_json::to_string_pretty(p).unwrap_or_default() + "\n"
}

/// Write the part into `dir` as `<part>_<package>.part.json`.
pub fn write(dir: &Path, s: &Series, p: &PartDef) -> Result<PathBuf, String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let path = dir.join(format!("{}.part.json", s.file_stem(&p.name)));
    std::fs::write(&path, to_text(p)).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(path)
}

const BUNDLED: &[&str] = &[include_str!("../zeners/1N47xxA.zener.json")];

#[cfg(test)]
mod tests {
    use super::*;

    /// 1N4735A as Vishay's table writes it.
    fn row() -> Row {
        Row { part: "1N4735A".into(), vz: 6.2, izt: Some(0.041), izk: Some(0.001), zzt: Some(2.0), zzt_typ: true, zzk: Some(700.0), ir: Some(10e-6), vr: Some(3.0), izm: Some(0.146) }
    }

    /// The bundled 1N47xxA parts are what `make` writes from their rows, hold their voltage at IZT, and carry the
    /// ratings of the row and the series.
    #[test]
    fn the_bundled_zeners_are_made_from_their_rows() {
        let s = Series::for_part("1N4735A").unwrap();
        let p = make(&s, &row()).unwrap();
        let f = fitted(&s, &row()).unwrap();
        let vz = f.rows.iter().find(|r| r.item == "VZ").unwrap();
        assert!((vz.model - 6.2).abs() < 1e-3, "{vz:?}");
        let rt = p.ratings.as_ref().unwrap();
        assert_eq!((rt.i_max, rt.p_max), (Some(0.146), Some(s.power_w)));
        let bundled = crate::EXAMPLES.iter().find(|e| e.0 == "1N4735A_DO-41").unwrap().1;
        assert_eq!(to_text(&p), bundled.replace("\r\n", "\n"));
        assert!(s.bundle.iter().all(|b| crate::EXAMPLES.iter().any(|e| e.0 == s.file_stem(b))), "every bundled 1N47xxA part is in EXAMPLES");
    }

    /// The bundled series' parts written again from their own rating rows, after the zener fit changed.
    #[test]
    #[ignore = "writes crates/part-lib/examples/1N47*.part.json"]
    fn write_the_bundled_zeners() {
        let num = |t: &str| -> f64 {
            let t = t.trim();
            let digits: String = t.chars().take_while(|c| c.is_ascii_digit() || *c == '.').collect();
            let unit = t[digits.len()..].trim_start();
            digits.parse::<f64>().unwrap() * if unit.starts_with('m') { 1e-3 } else if unit.starts_with('µ') { 1e-6 } else { 1.0 }
        };
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples");
        for s in Series::bundled() {
            for part in &s.bundle {
                let path = dir.join(format!("{}.part.json", s.file_stem(part)));
                let p: PartDef = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
                let rows = &p.ratings.as_ref().unwrap().rows;
                let get = |name: &str| rows.iter().find(|r| r.name == name).map(|r| (num(&r.value), num(r.condition.split('=').next_back().unwrap()), r.value.contains("typ")));
                let (Some((vz, izt, _)), Some((zzt, _, typ))) = (get("ツェナー電圧"), get("ツェナーインピーダンス")) else { continue };
                let (zzk, ir) = (get("膝のインピーダンス"), get("漏れ電流"));
                let r = Row { part: part.clone(), vz, izt: Some(izt), izk: zzk.map(|z| z.1), zzt: Some(zzt), zzt_typ: typ, zzk: zzk.map(|z| z.0), ir: ir.map(|i| i.0), vr: ir.map(|i| i.1), izm: p.ratings.as_ref().unwrap().i_max };
                write(&dir, &s, &make(&s, &r).unwrap()).unwrap();
            }
        }
    }

    #[test]
    fn a_row_without_its_test_current_says_so() {
        let s = Series::for_part("1N4735A").unwrap();
        assert!(make(&s, &Row { izt: None, ..row() }).unwrap_err().contains("IZT"));
    }
}
