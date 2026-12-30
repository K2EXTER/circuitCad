//! Schottky barrier rectifiers made from the makers' tables and typical curves: one file per data sheet in `schottkys/`
//! (`*.schottky.json`), one row per reverse voltage. Vishay SS12〜SS16 (1 A, SMA), SS22〜SS26 (2 A, SMB) and SS32〜SS36
//! (3 A, SMC), and the 90 and 100 V SS2H9, SS2H10, SS3H9 and SS3H10: the rectifiers of a power input, a buck converter's catch diode and reverse-polarity protection. Like the TVS
//! diodes (`tvs.rs`) the parts are made when the library is read, and each data sheet is one row of the parts list with a
//! drum of its reverse voltages (`drumfam`).
//!
//! The data sheet draws one forward curve (and one capacitance curve) for the lower voltages (solid) and one for the higher
//! (dashed); a group of the table is the parts one curve is for. Its model is the diode fit of the bundled parts
//! (`fit::diode`): `IS`, `N`, `RS` from the 25 °C curve, `EG` from the 150 °C one, `CJO`/`VJ`/`M` from the capacitance, and
//! the breakdown at the row's VRRM with the table's maximum IR. A group may take its readings from a bundled part's fit
//! (`fits/SS14_SMA.fit.json`); those parts (SS14, SS32〜SS34, SS36) are bundled files as well, and the files win.

use crate::PartDef;
use crate::drumfam::{Family, Member};
use crate::fit;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// One data sheet: its table and what all its parts share.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Series {
    pub maker: String,
    /// "SS12〜SS16".
    pub series: String,
    /// "SMA (DO-214AC)".
    pub size: String,
    pub datasheet: String,
    /// The data sheet and its revision (the model's origin).
    pub source: String,
    /// When the numbers were checked against the data sheet.
    pub checked: String,
    /// The average forward current IF(AV) (A) and the peak forward surge current IFSM (8.3 ms half sine) (A).
    pub if_av: f64,
    pub ifsm: f64,
    /// The junction temperatures (°C).
    pub tj: (f64, f64),
    /// The typical thermal resistances, junction to air and to lead (°C/W), and the board they are for.
    pub theta_ja: f64,
    pub theta_jl: f64,
    pub theta_note: String,
    /// The maximum reverse current at the rated voltage, 25 °C (mA).
    pub ir_max_ma: f64,
    /// The typical one of the reverse figure (mA): the model's breakdown starts with it instead of the maximum, for a part whose
    /// saturation current alone is near the maximum (SS2H9 to SS3H10).
    #[serde(default)]
    pub ir_typ_ma: Option<f64>,
    /// The temperature `Group::ir_100_ma` is given at (°C).
    #[serde(default = "hundred")]
    pub ir_hot_temp: f64,
    /// The footprint: its name, the pads' centre distance, their length along the part and their width (mm), the height (mm).
    pub footprint: String,
    pub pitch: f64,
    pub pad_len: f64,
    pub pad_width: f64,
    pub height: f64,
    pub groups: Vec<Group>,
    pub rows: Vec<Row>,
}

fn hundred() -> f64 {
    100.0
}

/// The parts one pair of typical curves is for.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Group {
    /// The curve's name in the data sheet ("SS12〜SS14 の実線").
    pub curve: String,
    /// The maximum forward voltage at IF(AV) (V) and the maximum reverse current at 100 °C (mA).
    pub vf_max: f64,
    pub ir_100_ma: f64,
    /// The readings from a bundled part's fit (`fits/<fit>.fit.json`) ...
    #[serde(default)]
    pub fit: Option<String>,
    /// ... or here, in the form of a fit file (`fit::DiodeSpec`'s `forward`, `hot`, `capacitance`).
    #[serde(default)]
    pub forward: Option<Value>,
    #[serde(default)]
    pub hot: Option<Value>,
    #[serde(default)]
    pub capacitance: Option<Value>,
    /// How the readings were made (kept for the record).
    #[serde(default)]
    pub remarks: Vec<String>,
}

/// One row of the table: (part number, marking, VRRM (V), the group of its curves).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Row(pub String, pub String, pub f64, pub usize);

const BUNDLED: &[&str] = &[
    include_str!("../schottkys/SS1.schottky.json"),
    include_str!("../schottkys/SS2.schottky.json"),
    include_str!("../schottkys/SS3.schottky.json"),
    include_str!("../schottkys/SS2H.schottky.json"),
    include_str!("../schottkys/SS3H.schottky.json"),
];

/// The bundled fits a group may take its readings from.
const FITS: &[(&str, &str)] = &[
    ("SS14_SMA", include_str!("../fits/SS14_SMA.fit.json")),
    ("SS34_SMC", include_str!("../fits/SS34_SMC.fit.json")),
    ("SS36_SMC", include_str!("../fits/SS36_SMC.fit.json")),
];

/// The sentence shown instead of the rectifier's "no trr" note.
const NO_RECOVERY: &str = "逆回復は扱いません (ショットキーは多数キャリアで動き、蓄積する電荷がほとんど無い。データシートにも trr は無い)。";

impl Series {
    /// The bundled series (a file that does not read is a bug: the test reads them all).
    pub fn bundled() -> Vec<Series> {
        BUNDLED
            .iter()
            .filter_map(|t| serde_json::from_str(t).ok())
            .collect()
    }
    /// "SMA/DO-214AC", as the bundled parts' descriptions write the package.
    fn size_short(&self) -> String {
        self.size.replace(" (", "/").replace(')', "")
    }
}

/// Every part of the bundled series (made once). The parts that are bundled files too are made here as well; the library
/// keeps the file's.
pub fn bundled_parts() -> &'static [PartDef] {
    static PARTS: std::sync::OnceLock<Vec<PartDef>> = std::sync::OnceLock::new();
    PARTS.get_or_init(|| {
        Series::bundled()
            .iter()
            .flat_map(|s| s.rows.iter().filter_map(move |r| make(s, r).ok()))
            .collect()
    })
}

/// Like C's "%g" for the numbers of a data sheet ("0.2", "6").
fn g(x: f64) -> String {
    let s = format!("{x:.4}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s.is_empty() || s == "-" {
        "0".into()
    } else {
        s.to_string()
    }
}

/// The series as families of the parts list: one drum of the reverse voltages with the maximum forward voltage.
pub fn families() -> Vec<Family> {
    Series::bundled()
        .iter()
        .map(|s| {
            let (members, default) = crate::drumfam::order(
                s.rows.iter().map(|r| (Member { name: r.0.clone(), key: r.2, label: format!("{} V (VF {} V)", g(r.2), vf_text(s.groups[r.3].vf_max)) }, r.0.clone())).collect(),
            );
            let lo = members.first().map_or(0.0, |m| m.key);
            let hi = members.last().map_or(0.0, |m| m.key);
            Family {
                maker: s.maker.clone(),
                series: s.series.clone(),
                kind: format!("ショットキーバリアダイオード ({} A)", g(s.if_av)),
                size: s.size.clone(),
                default,
                members,
                drum: "逆電圧 VRRM (順方向電圧 VF)",
                drum_tip: "VRRM は逆向きにかけてよい電圧の最大。回路の最大の電圧 (入力の電源電圧 + 揺れ) より 1.5〜2 倍ほど高いものを選びます。かっこは定格の電流を流したときの順方向電圧の最大で、低いほど損失 (VF × 電流) が小さい。耐圧の高いものほど VF が高い。ホイール・上下のドラッグ・上下の行のクリックで回します",
                range: format!("VRRM ({}〜{} V)", g(lo), g(hi)),
                search: "ショットキー 整流 ダイオード 逆流防止 還流 キャッチ 降圧 DC-DC SS14 SS34 SS210 SS310 100V",
            }
        })
        .collect()
}

/// "0.50", "0.75": the maximum VF as the data sheet prints it (two decimals).
fn vf_text(v: f64) -> String {
    format!("{v:.2}")
}

/// The readings of one row in the form of a fit file (`kind: diode`).
fn spec_value(s: &Series, r: &Row) -> Result<Value, String> {
    let grp = s
        .groups
        .get(r.3)
        .ok_or_else(|| format!("{}: 群 {} がありません", r.0, r.3))?;
    let (forward, hot, capacitance, no_recovery) = match &grp.fit {
        Some(name) => {
            let text = FITS
                .iter()
                .find(|(n, _)| n == name)
                .ok_or_else(|| format!("{}: 読みのファイル {name} がありません", r.0))?
                .1;
            let v: Value = serde_json::from_str(text).map_err(|e| format!("{name}: {e}"))?;
            (
                v["forward"].clone(),
                v["hot"].clone(),
                v["capacitance"].clone(),
                v["no_recovery"].as_str().unwrap_or(NO_RECOVERY).to_string(),
            )
        }
        None => (
            grp.forward
                .clone()
                .ok_or_else(|| format!("{}: forward がありません", r.0))?,
            grp.hot.clone().unwrap_or(Value::Null),
            grp.capacitance
                .clone()
                .ok_or_else(|| format!("{}: capacitance がありません", r.0))?,
            NO_RECOVERY.to_string(),
        ),
    };
    let (ir, which) = s.ir_typ_ma.map_or((s.ir_max_ma, "表の IR の最大"), |i| (i, "図の IR の代表値"));
    let mut v = json!({
        "kind": "diode",
        "part": r.0,
        "name": r.0,
        "read": s.checked,
        "source": s.source,
        "url": s.datasheet,
        "description": format!("{} ショットキーバリアダイオード {}V {}A ({}、帯の側がカソード K)。データシート ({}) の代表特性から作った等価モデル", r.0, g(r.2), g(s.if_av), s.size_short(), s.maker),
        "forward": forward,
        "breakdown": {"v": r.2, "i": ir * 1e-3, "note": format!("降伏はデータシートに無いので、繰り返しの最大逆電圧 VRRM {} V に置いた (電流は{which} {} mA。実物は、ふつうこれより高い電圧で降伏します)", g(r.2), g(ir))},
        "capacitance": capacitance,
        "no_recovery": no_recovery,
    });
    if !hot.is_null() {
        v["hot"] = hot;
    }
    Ok(v)
}

/// The model of one row (`fit::fit` of the bundled diodes).
pub fn fitted(s: &Series, r: &Row) -> Result<fit::Fitted, String> {
    let spec: fit::Spec =
        serde_json::from_value(spec_value(s, r)?).map_err(|e| format!("{}: {e}", r.0))?;
    fit::fit(&spec).map_err(|e| format!("{}: {e}", r.0))
}

/// The part of one row.
pub fn make(s: &Series, r: &Row) -> Result<PartDef, String> {
    let f = fitted(s, r)?;
    let grp = &s.groups[r.3];
    let rows = vec![
        json!({"name": "順方向電圧 VF", "value": format!("{} V (最大)", vf_text(grp.vf_max)), "condition": format!("IF = {} A、パルスで測る", g(s.if_av))}),
        json!({"name": "逆電流 IR", "value": format!("{} mA (最大)", g(s.ir_max_ma)), "condition": format!("VR = {} V、25 ℃", g(r.2))}),
        json!({"name": "逆電流 IR", "value": format!("{} mA (最大)", g(grp.ir_100_ma)), "condition": format!("VR = {} V、{} ℃ (温度で大きく増える)", g(r.2), g(s.ir_hot_temp))}),
        json!({"name": "サージ電流 IFSM", "value": format!("{} A", g(s.ifsm)), "condition": "8.3 ms の半波 1 回"}),
        json!({"name": "熱抵抗 θJA", "value": format!("{} ℃/W (代表)", g(s.theta_ja)), "condition": s.theta_note}),
        json!({"name": "熱抵抗 θJL", "value": format!("{} ℃/W (代表)", g(s.theta_jl)), "condition": "接合部からリードまで"}),
        json!({"name": "接合部の温度", "value": format!("{}〜+{} ℃", g(s.tj.0), g(s.tj.1))}),
        json!({"name": "捺印", "value": r.1}),
    ];
    let part = json!({
        "name": r.0,
        "category": "ショットキー",
        "description": f.description,
        "datasheet": s.datasheet,
        "prefix": "D",
        "footprint_name": s.footprint,
        "glyph": "schottky",
        "pins": [{"number": "1", "name": "K", "side": "right"}, {"number": "2", "name": "A", "side": "left"}],
        "package": {"type": "chip2", "pitch": s.pitch, "pad_len": s.pad_len, "pad_width": s.pad_width},
        "height": s.height,
        "sim": {
            "kind": "model",
            "element": "D",
            "name": r.0,
            "text": f.text,
            "pins": ["2", "1"],
            "limits": f.limits,
            "origin": {"kind": "equivalent", "source": f.source},
        },
        "ratings": {"v_max": r.2, "i_max": s.if_av, "theta_ja": s.theta_ja, "t_max": s.tj.1, "rows": rows},
    });
    serde_json::from_value(part).map_err(|e| format!("{}: {e}", r.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every row makes a valid part whose model lands on its readings: the 25 °C forward points within 1.5 %, the
    /// capacitance within 12 % (the bundled SS34's at 0.2 V: 10 %), and at the rated current under the table's maximum
    /// VF. The parts that are bundled files too get the files' model.
    #[test]
    fn every_schottky_row_makes_a_part_on_its_curves() {
        let series = Series::bundled();
        assert_eq!(series.len(), BUNDLED.len(), "a table does not read");
        let mut n = 0;
        for s in &series {
            for r in &s.rows {
                let p = make(s, r).unwrap_or_else(|e| panic!("{e}"));
                assert!(!p.has_errors(), "{}: {:?}", p.name, p.validate());
                assert!(p.footprint().unwrap().tight_pads().is_empty(), "{}", p.name);
                let f = fitted(s, r).unwrap();
                for row in f.rows.iter().filter(|x| !x.compare_only) {
                    let lim = if row.at.contains("25 °C") {
                        // (the 100 V parts' curve bends once more at small currents than one diode does: 16 mV at 15 mA)
                        if s.ir_hot_temp > 100.0 { 4.5 } else { 1.5 }
                    } else if row.item == "CJ" {
                        12.0
                    } else {
                        continue;
                    };
                    assert!(row.error_pct().abs() < lim, "{}: {row:?}", p.name);
                }
                let at = format!("{} A (25 °C)", g(s.if_av));
                let vf = f
                    .rows
                    .iter()
                    .find(|x| x.at == at)
                    .unwrap_or_else(|| panic!("{}: no reading at {at}", p.name))
                    .model;
                assert!(
                    vf < s.groups[r.3].vf_max,
                    "{}: VF {vf} at the rated current is above the table's maximum",
                    p.name
                );
                if let Some((_, text)) = crate::EXAMPLES
                    .iter()
                    .find(|(_, t)| serde_json::from_str::<PartDef>(t).is_ok_and(|d| d.name == r.0))
                {
                    let file: PartDef = serde_json::from_str(text).unwrap();
                    assert_eq!(
                        file.sim.unwrap().text,
                        p.sim.as_ref().unwrap().text,
                        "{}: the bundled file's model is not the series'",
                        r.0
                    );
                }
                n += 1;
            }
        }
        assert_eq!(n, 19);
        let names: std::collections::HashSet<&str> =
            bundled_parts().iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names.len(), n, "part numbers are not repeated");
    }

    /// One family per data sheet, ordered by VRRM, the drum's row reads the maximum VF, and the default is the 40 V part.
    #[test]
    fn each_data_sheet_is_a_family() {
        assert_eq!(families().len(), BUNDLED.len());
        let (f, m) = crate::drumfam::member("SS16").unwrap();
        assert_eq!(
            (f.series.as_str(), m.label.as_str()),
            ("SS12〜SS16", "60 V (VF 0.75 V)")
        );
        assert_eq!(f.default, "SS14");
        for p in bundled_parts() {
            assert!(
                crate::drumfam::member(&p.name).is_some(),
                "{} in no family",
                p.name
            );
        }
    }
}
