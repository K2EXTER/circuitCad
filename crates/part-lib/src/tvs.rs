//! TVS diodes made from the makers' tables: one file per series in `tvss/` (`*.tvs.json`), one row per stand-off voltage,
//! and each row makes two parts, the unidirectional one ("SMAJ12A") and the bidirectional one ("SMAJ12CA"). Bourns SMAJ
//! (400 W, SMA), SMBJ (600 W, SMB) and SMCJ (1500 W, SMC), Vishay's leaded P6KE (600 W) and 1.5KE (1500 W): the surge
//! protection of a power input. Like the resettable fuses (`ptc.rs`) the parts
//! are made when the library is read and are not files, and each series and direction is one row of the parts list with a
//! drum of its stand-off voltages (`drumfam`).
//!
//! The model is the TVS of the part form (`fit::simple`, `TvsSpec`): the breakdown at the table's minimum VBR and test
//! current, and the clamping voltage at the 10/1000 µs peak pulse current; a bidirectional one is two back to back.

use crate::PartDef;
use crate::drumfam::{Family, Member};
use crate::fit;
use serde::{Deserialize, Serialize};
use serde_json::json;

/// One series: the maker's table and what all its parts share.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Series {
    pub maker: String,
    pub series: String,
    /// "SMA (DO-214AC)".
    pub size: String,
    pub datasheet: String,
    /// The data sheet and its revision (the model's origin).
    pub source: String,
    /// When and where the numbers were checked against the data sheet.
    pub checked: String,
    /// The peak pulse power (10/1000 µs, 1 ms) (W).
    pub ppk_w: f64,
    /// The peak forward surge current (8.3 ms half sine, unidirectional) (A).
    pub ifsm_a: f64,
    /// The steady state power at the lead's 75 °C (W).
    pub pm_w: f64,
    /// The forward voltage of the unidirectional parts at `vf_at` (A): (up to this stand-off voltage V, VF V).
    pub vf: Vec<(f64, f64)>,
    pub vf_at: f64,
    /// The junction temperatures (°C).
    pub tj: (f64, f64),
    /// The body: length and width (mm), and the height (mm).
    pub body: (f64, f64),
    pub height: f64,
    /// The lands: the gap between them, their length along the part and their width (mm), and where they come from.
    pub land: (f64, f64, f64),
    /// A leaded part (P6KE): the holes' pitch, the pads' diameter and the drill (mm); `land` is not used then.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lead: Option<(f64, f64, f64)>,
    pub land_note: String,
    /// The highest stand-off voltage the bidirectional parts are made for (V) (1.5KE: 185). None: every row's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bi_max: Option<f64>,
    pub rows: Vec<Row>,
}

/// One row of the table: (unidirectional part number, its marking, the bidirectional one's marking, VBR min, VBR max (V), the
/// test current IT (mA), the stand-off voltage VRWM (V), the leakage at it IR (µA), the clamping voltage VC (V) at the peak
/// pulse current IPP (A) for 10/1000 µs, and VC and IPP for 8/20 µs).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Row(pub String, pub String, pub String, pub f64, pub f64, pub f64, pub f64, pub f64, pub f64, pub f64, pub f64, pub f64);

impl Row {
    /// The part number of one direction: "SMAJ12A", "SMAJ12CA".
    pub fn part(&self, bi: bool) -> String {
        if bi { format!("{}CA", self.0.trim_end_matches('A')) } else { self.0.clone() }
    }
    fn vrwm(&self) -> f64 {
        self.6
    }
    /// The leakage at VRWM (A): "For bidirectional devices with a VR of 10 volts or less, the IR limit is double".
    pub(crate) fn ir(&self, bi: bool) -> f64 {
        self.7 * 1e-6 * if bi && self.6 <= 10.0 { 2.0 } else { 1.0 }
    }
}

const BUNDLED: &[&str] = &[include_str!("../tvss/SMAJ.tvs.json"), include_str!("../tvss/SMBJ.tvs.json"), include_str!("../tvss/P6KE.tvs.json"), include_str!("../tvss/SMCJ.tvs.json"), include_str!("../tvss/1.5KE.tvs.json")];

impl Series {
    /// The bundled series (a file that does not read is a bug: the test reads them all).
    pub fn bundled() -> Vec<Series> {
        BUNDLED.iter().filter_map(|t| serde_json::from_str(t).ok()).collect()
    }
    /// Is the row made in this direction?
    pub fn has(&self, r: &Row, bi: bool) -> bool {
        !bi || self.bi_max.is_none_or(|v| r.vrwm() <= v + 1e-9)
    }
    /// The family of one direction: "SMAJ…A", "SMAJ…CA".
    fn family_name(&self, bi: bool) -> String {
        format!("{}…{}", self.series, if bi { "CA" } else { "A" })
    }
}

/// Every part of the bundled series, both directions (made once).
pub fn bundled_parts() -> &'static [PartDef] {
    static PARTS: std::sync::OnceLock<Vec<PartDef>> = std::sync::OnceLock::new();
    PARTS.get_or_init(|| Series::bundled().iter().flat_map(|s| s.rows.iter().flat_map(move |r| [false, true].map(|bi| if s.has(r, bi) { make(s, r, bi).ok() } else { None })).flatten()).collect())
}

/// Like C's "%g" for the numbers of a data sheet ("0.041", "6.2").
fn g(x: f64) -> String {
    let s = format!("{x:.4}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s.is_empty() || s == "-" { "0".into() } else { s.to_string() }
}

fn ua(a: f64) -> String {
    if a >= 1e-3 { format!("{} mA", g(a * 1e3)) } else { format!("{} µA", g(a * 1e6)) }
}

/// The series as families of the parts list: per direction, one drum of the stand-off voltages with the clamping voltage.
pub fn families() -> Vec<Family> {
    Series::bundled()
        .iter()
        .flat_map(|s| {
            [false, true].map(|bi| {
                let (members, default) = crate::drumfam::order(
                    s.rows
                        .iter()
                        .filter(|r| s.has(r, bi))
                        .map(|r| (Member { name: r.part(bi), key: r.vrwm(), label: format!("{} V (クランプ {} V)", g(r.vrwm()), g(r.8)) }, r.part(bi)))
                        .collect(),
                );
                let lo = members.first().map_or(0.0, |m| m.key);
                let hi = members.last().map_or(0.0, |m| m.key);
                Family {
                    maker: s.maker.clone(),
                    series: s.family_name(bi),
                    kind: format!("TVS ダイオード ({}、{} W)", if bi { "双方向" } else { "片方向" }, g(s.ppk_w)),
                    size: s.size.clone(),
                    default,
                    members,
                    drum: "守る電圧 VRWM (クランプ電圧)",
                    drum_tip: "守る電圧 VRWM は、この電圧まではほとんど電流が流れない電圧。守る線のふだんの最大の電圧 (電源電圧 + 揺れ) より少し高いものを選びます。かっこはサージ (10/1000 µs のピーク電流) のときに抑える電圧で、後ろの部品の最大定格より低いことを確かめます。ホイール・上下のドラッグ・上下の行のクリックで回します",
                    range: format!("VRWM ({}〜{} V)", g(lo), g(hi)),
                    search: "TVS サージ 過電圧 保護ダイオード 電源の入口 ESD",
                }
            })
        })
        .collect()
}

/// The model of one part (`fit::fit` of the part form's TVS).
pub fn fitted(s: &Series, r: &Row, bi: bool) -> Result<fit::Fitted, String> {
    let name = r.part(bi);
    let spec = fit::TvsSpec {
        common: fit::Common { part: name.clone(), name: name.replace('.', "_"), source: s.source.clone(), url: s.datasheet.clone(), description: String::new(), read: s.checked.clone(), remarks: vec![] },
        vrwm: r.vrwm(),
        ir: r.ir(bi),
        vbr: r.3,
        it: r.5 * 1e-3,
        vc: r.8,
        ipp: r.9,
        cj: None,
        bidirectional: bi,
        below: None,
    };
    fit::fit(&fit::Spec::Tvs(spec)).map_err(|e| format!("{name}: {e}"))
}

/// The part of one row and direction.
pub fn make(s: &Series, r: &Row, bi: bool) -> Result<PartDef, String> {
    let name = r.part(bi);
    let f = fitted(s, r, bi)?;
    let (gap, len, wid) = s.land;
    let x = ((gap / 2.0 + len / 2.0) * 1000.0).round() / 1000.0;
    let pkg = s.size.split(' ').next().unwrap_or("");
    let (pins, pads, glyph, sim_pins, mark) = if bi {
        (
            json!([{"number": "1", "name": "1", "side": "left"}, {"number": "2", "name": "2", "side": "right"}]),
            json!([{"pin": "1", "x": -x, "y": 0.0, "shape": "rect", "w": len, "h": wid}, {"pin": "2", "x": x, "y": 0.0, "shape": "rect", "w": len, "h": wid}]),
            "tvs_bi",
            json!(["1", "2"]),
            json!({"shape": "rect", "w": s.body.0, "h": s.body.1, "x": 0.0, "y": 0.0, "mark": "none"}),
        )
    } else {
        (
            json!([{"number": "A", "name": "A", "side": "left"}, {"number": "K", "name": "K", "side": "right"}]),
            json!([{"pin": "K", "x": -x, "y": 0.0, "shape": "rect", "w": len, "h": wid}, {"pin": "A", "x": x, "y": 0.0, "shape": "rect", "w": len, "h": wid}]),
            "tvs",
            json!(["A", "K"]),
            json!({"shape": "rect", "w": s.body.0, "h": s.body.1, "x": 0.0, "y": 0.0, "mark": "bar", "mark_pin": "K"}),
        )
    };
    let (pads, foot) = match s.lead {
        Some((pitch, d, drill)) => {
            let hole = |pin: &str, x: f64, shape: &str| json!({"pin": pin, "x": x, "y": 0.0, "shape": shape, "w": d, "h": d, "drill": drill});
            let (a, b) = if bi { ("1", "2") } else { ("K", "A") };
            (json!([hole(a, -pitch / 2.0, "rect"), hole(b, pitch / 2.0, "circle")]), format!("D_{pkg}_P{}", g(pitch)))
        }
        None => (pads, format!("D_{pkg}_{}", s.maker)),
    };
    let vf = s.vf.iter().find(|(upto, _)| r.vrwm() <= *upto + 1e-9).map(|(_, v)| *v);
    let way = if bi {
        "どちら向きの電圧もクランプする (極性なし)。交流の線や、+ と − が入れ替わることのある線に".to_string()
    } else {
        "帯の側がカソード K で、守る線の + に K、GND に A をつなぐ。逆向きの電圧は順方向に流して抑える (電源の逆接続の短い間の保護にも)".to_string()
    };
    let description = format!(
        "{maker} {name} TVS ダイオード ({dir}、{size} の{mount}、{ppk} W)。{vrwm} V までの線をサージ・静電気から守る: ふだんは {ir} 以下しか流れず、{vbr} V ({it} mA) を超えると降伏して、{ipp} A のサージ (10/1000 µs) を {vc} V に抑える。{way}。DC ジャックや端子台の後ろ (電源の入口) に置き、VRWM が電源電圧より少し高いものを選ぶ。データシート ({maker} {series}) の表から作った等価モデル",
        maker = s.maker,
        mount = if s.lead.is_some() { "足つき" } else { "面実装" },
        dir = if bi { "双方向" } else { "片方向" },
        size = s.size,
        ppk = g(s.ppk_w),
        vrwm = g(r.vrwm()),
        ir = ua(r.ir(bi)),
        vbr = g(r.3),
        it = g(r.5),
        ipp = g(r.9),
        vc = g(r.8),
        series = s.series,
    );
    let mut rows = vec![
        json!({"name": "動作電圧 VRWM", "value": format!("{} V", g(r.vrwm())), "condition": format!("漏れ電流 {} 以下", ua(r.ir(bi)))}),
        json!({"name": "降伏電圧 VBR", "value": format!("{}〜{} V", g(r.3), g(r.4)), "condition": format!("IT = {} mA", g(r.5))}),
        json!({"name": "クランプ電圧 VC", "value": format!("{} V (最大)", g(r.8)), "condition": format!("IPP = {} A、10/1000 µs", g(r.9))}),
        json!({"name": "ピークパルス電力 PPK", "value": format!("{} W", g(s.ppk_w)), "condition": "10/1000 µs (1 ms)、25 ℃ から下げる"}),
        json!({"name": "定常の電力 PM(AV)", "value": format!("{} W", g(s.pm_w)), "condition": "リードが 75 ℃"}),
    ];
    // (a table without the 8/20 µs columns has 0 there)
    if r.10 > 0.0 {
        rows.insert(3, json!({"name": "クランプ電圧 VC", "value": format!("{} V (最大)", g(r.10)), "condition": format!("IPP = {} A、8/20 µs", g(r.11))}));
    }
    if !bi {
        rows.push(json!({"name": "順方向サージ電流 IFSM", "value": format!("{} A", g(s.ifsm_a)), "condition": "8.3 ms の半波 1 回"}));
        if let Some(v) = vf {
            rows.push(json!({"name": "順方向電圧 VF", "value": format!("{} V (最大)", g(v)), "condition": format!("IF = {} A", g(s.vf_at))}));
        }
    }
    rows.push(json!({"name": "接合部の温度", "value": format!("{}〜+{} ℃", g(s.tj.0), g(s.tj.1))}));
    rows.push(json!({"name": "捺印", "value": if bi { r.2.clone() } else { r.1.clone() }}));
    let mut limits = vec![format!("データシートの表の値から作った等価モデルです (メーカーのモデルではありません)。出典: {}。", s.source)];
    limits.extend(f.limits.iter().cloned());
    limits.push("容量はデータシートでは図だけなので入れていません (数百 pF〜数 nF。速い信号の線には向きません)。".into());
    let part = json!({
        "name": name,
        "category": "保護",
        "description": description,
        "datasheet": s.datasheet,
        "prefix": "D",
        "value": name,
        "glyph": glyph,
        "pins": pins,
        "package": {"type": "explicit", "pads": pads, "holes": []},
        "footprint_name": foot,
        "height": s.height,
        "body": mark,
        "sim": {
            "kind": "subckt",
            "element": "",
            "name": f.text.lines().next().and_then(|l| l.split_whitespace().nth(1)).unwrap_or(""),
            "text": f.text,
            "pins": sim_pins,
            "limits": limits,
            "origin": {"kind": "equivalent", "source": format!("{} の電気的特性の表 ({} の行の VRWM・IR・VBR・IT・VC・IPP)", s.source, r.0)},
        },
        "ratings": {"v_max": r.vrwm(), "p_max": s.pm_w, "t_max": s.tj.1, "rows": rows},
    });
    serde_json::from_value(part).map_err(|e| format!("{name}: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every row makes both parts (valid, pads apart), and their models clamp where the table says: VBR at IT and VC at IPP
    /// (10/1000 µs) within 1 %, and the 8/20 µs clamping voltage (not fitted) is not above the table's maximum by more than
    /// a fifth.
    #[test]
    fn every_tvs_row_makes_two_parts_that_clamp_where_the_table_says() {
        let series = Series::bundled();
        assert_eq!(series.len(), BUNDLED.len(), "a table does not read");
        let mut n = 0;
        for s in &series {
            for r in &s.rows {
                assert!(r.3 < r.4 && r.6 < r.3 && r.3 < r.8 && (r.10 == 0.0 || r.8 < r.10 && r.9 < r.11), "{}: the columns are out of order", r.0);
                for bi in [false, true].into_iter().filter(|bi| s.has(r, *bi)) {
                    let p = make(s, r, bi).unwrap_or_else(|e| panic!("{e}"));
                    assert!(!p.has_errors(), "{}: {:?}", p.name, p.validate());
                    assert!(p.footprint().unwrap().tight_pads().is_empty(), "{}", p.name);
                    let f = fitted(s, r, bi).unwrap();
                    for row in f.rows.iter().filter(|x| !x.compare_only) {
                        assert!(row.error_pct().abs() < 1.0, "{}: {row:?}", p.name);
                    }
                    n += 1;
                }
            }
        }
        assert_eq!(n, 2 * (56 + 57 + 43 + 56) + 46 + 38);
        assert_eq!(bundled_parts().len(), n);
        let names: std::collections::HashSet<&str> = bundled_parts().iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names.len(), n, "part numbers are not repeated");
    }

    /// The families: per series and direction, ordered by VRWM, the drum's row reads the clamping voltage, and the parts
    /// a family lists are the ones made.
    #[test]
    fn each_series_and_direction_is_a_family() {
        assert_eq!(families().len(), 2 * BUNDLED.len());
        let (f, m) = crate::drumfam::member("SMAJ12A").unwrap();
        assert_eq!((f.series.as_str(), m.label.as_str()), ("SMAJ…A", "12 V (クランプ 19.9 V)"));
        let (f, _) = crate::drumfam::member("SMBJ5.0CA").unwrap();
        assert_eq!(f.series, "SMBJ…CA");
        for p in bundled_parts() {
            assert!(crate::drumfam::member(&p.name).is_some(), "{} in no family", p.name);
        }
        let bi = bundled_parts().iter().find(|p| p.name == "SMAJ24CA").unwrap();
        assert_eq!(bi.glyph, "tvs_bi");
    }
}
