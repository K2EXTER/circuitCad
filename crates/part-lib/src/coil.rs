//! Power inductors made from a maker's lineup table: one row per part number (inductance, tolerance, DCR, the heating
//! and the saturation currents, the self-resonant frequency; read by `datasheet::lineup::inductor`) and what holds for
//! the whole series (body, recommended land pattern, how far the inductance has fallen at Isat, temperatures), written
//! once in a `*.coil.json` (`crates/part-lib/coils/`). The model is the chip part's inductor (`passive`): DCR in
//! series, the saturation as L / (1 + (I / i0)²) through Isat, the winding's capacitance from the SRF. The rated
//! currents go into `ratings.coil`, which a transient run checks (`sim_core::ripple_reports`).

use crate::PartDef;
use crate::passive::{self, PassiveKind, PassiveTemplate};
use serde::{Deserialize, Serialize};
use serde_json::json;

/// What holds for the whole series (`*.coil.json`).
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Series {
    /// "Bourns"
    pub maker: String,
    /// "SRN6045"
    pub series: String,
    /// What the series is, in the part's description ("半シールド").
    pub feature: String,
    pub datasheet: String,
    /// The data sheet as named in the part.
    pub source: String,
    pub checked: String,
    /// Operating temperature range (°C), the part's own rise included.
    pub temp: [f64; 2],
    /// How far the inductance has fallen at Isat (0.3 = 30 %).
    pub sat_drop: f64,
    /// The temperature rise at the rated rms current (°C).
    pub rise_c: f64,
    /// Body (mm): width across the pads, depth along them, height.
    pub body_w: f64,
    pub body_d: f64,
    pub height: f64,
    /// Recommended land pattern (mm): each pad's width (across) and length, and the distance between the pads' centres.
    pub pad_w: f64,
    pub pad_l: f64,
    pub pad_pitch: f64,
    /// How the part number is ordered, in the description.
    pub order_note: String,
    /// The part numbers bundled with the program.
    pub bundle: Vec<String>,
    /// The rows typed from the data sheet, for a series whose table the lineup reader cannot read (Murata's
    /// specification sheets write the tolerance as "M: ±20" and the DCR as "0.24±20%"); empty when the PDF is read.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub rows: Vec<Row>,
    /// The tolerance (%) of each letter after the value's code in the part number ("M": 20, "N": 30), for a table
    /// without a tolerance column (TDK VLS: "VLS5045EX-1R0N", "VLS3015CX-100M-1").
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub tol_letters: std::collections::BTreeMap<String, f64>,
}

/// One row of the lineup table.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Row {
    pub part: String,
    pub l_uh: f64,
    pub tol_pct: Option<f64>,
    pub dcr_ohm: Option<f64>,
    /// The table's DCR is a maximum (else typical).
    pub dcr_max: bool,
    pub i_rms: Option<f64>,
    pub i_sat: Option<f64>,
    pub srf_hz: Option<f64>,
    /// The table's Q and the frequency it is measured at (Hz): the core's loss (P5).
    pub q: Option<f64>,
    pub q_hz: Option<f64>,
}

impl Series {
    /// The bundled series' tables (`crates/part-lib/coils/`).
    pub fn bundled() -> Vec<Series> {
        BUNDLED.iter().filter_map(|t| serde_json::from_str(t).ok()).collect()
    }

    /// The bundled series whose name the part number starts with ("SRN6045-100M").
    pub fn for_part(part: &str) -> Option<Series> {
        let up = part.to_ascii_uppercase();
        Series::bundled().into_iter().find(|s| !s.series.is_empty() && up.starts_with(&s.series.to_ascii_uppercase()))
    }

    pub fn named(name: &str) -> Option<Series> {
        Series::bundled().into_iter().find(|s| s.series.eq_ignore_ascii_case(name.trim()))
    }

    /// The tolerance a part number's letter says: the letter after the value's code ("100M", "1R0N", "R82Y").
    pub fn tol_of(&self, part: &str) -> Option<f64> {
        part.split('-').find_map(|seg| {
            let (code, letter) = seg.split_at(seg.len().checked_sub(1)?);
            let is_code = !code.is_empty() && code.chars().all(|c| c.is_ascii_digit() || c == 'R') && code.chars().any(|c| c.is_ascii_digit());
            if is_code { self.tol_letters.get(letter).copied() } else { None }
        })
    }

    /// The typed row of a part number (the packaging letter at the end left off: "LQH3NPN100MJRL").
    pub fn row(&self, part: &str) -> Option<&Row> {
        let up = part.trim().trim_end_matches('#').to_ascii_uppercase();
        self.rows.iter().find(|r| {
            let p = r.part.to_ascii_uppercase();
            up == p || (up.len() == p.len() + 1 && up.starts_with(&p))
        })
    }
}

/// Like C's "%g" for the numbers of a data sheet ("0.0586", "10", "2.52").
fn g(x: f64) -> String {
    let s = format!("{x:.6}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s.is_empty() || s == "-" { "0".into() } else { s.to_string() }
}

/// The part for one row of the table.
pub fn make(s: &Series, r: &Row) -> Result<PartDef, String> {
    let filled;
    let r = if r.tol_pct.is_none() && s.tol_of(&r.part).is_some() {
        filled = Row { tol_pct: s.tol_of(&r.part), ..r.clone() };
        &filled
    } else {
        r
    };
    let err = |what: &str| format!("{}: {what}", r.part);
    if r.l_uh.is_nan() || r.l_uh <= 0.0 {
        return Err(err("インダクタンスが読めていません"));
    }
    if !(s.body_w > 0.0 && s.pad_w > 0.0 && s.pad_l > 0.0 && s.pad_pitch > 0.0) {
        return Err(err("シリーズの表に本体の大きさと推奨のランド (pad_w・pad_l・pad_pitch) がありません"));
    }
    let l = r.l_uh * 1e-6;
    let mut t = PassiveTemplate::new(PassiveKind::Inductor, l);
    t.dcr = r.dcr_ohm;
    t.isat = r.i_sat;
    if s.sat_drop > 0.0 {
        t.ldrop = s.sat_drop;
    }
    if let Some(f0) = r.srf_hz {
        t.cp = passive::cp_from_srf(l, f0).ok();
    }
    if let (Some(q), Some(f)) = (r.q, r.q_hz) {
        t.rp = passive::rp_from_q(l, r.dcr_ohm.unwrap_or(0.0), t.cp.unwrap_or(0.0), q, f);
        t.q_at = t.rp.map(|_| (q, f));
    }
    let made = t.generate(&r.part)?;
    let value = passive::eng(l);
    let drop_pct = t.ldrop * 100.0;
    let mut desc = format!("{} {} パワーインダクタ ({}) {} µH", s.maker, s.series, s.feature, g(r.l_uh));
    if let Some(tol) = r.tol_pct {
        desc += &format!(" ±{} %", g(tol));
    }
    desc += "。";
    if let Some(dcr) = r.dcr_ohm {
        desc += &format!("DCR {} mΩ{}", g(dcr * 1000.0), if r.dcr_max { " 以下" } else { " (typ)" });
    }
    if let Some(i) = r.i_rms {
        desc += &format!("、定格電流 {} A (温度上昇 {} ℃)", g(i), g(s.rise_c));
    }
    if let Some(i) = r.i_sat {
        desc += &format!("、飽和電流 {} A (インダクタンスが {:.0} % 下がる電流)", g(i), drop_pct);
    }
    if let Some(f) = r.srf_hz {
        desc += &format!("、自己共振周波数 {} MHz", g(f / 1e6));
    }
    desc += &format!(
        "。本体 {} × {} × 高さ {} mm、パッドはデータシートの推奨ランド ({} × {} mm、中心の間隔 {} mm)。{}{} で確かめた ({})",
        g(s.body_w),
        g(s.body_d),
        g(s.height),
        g(s.pad_w),
        g(s.pad_l),
        g(s.pad_pitch),
        s.order_note,
        s.source,
        s.checked
    );
    let mut limits = made.limits.clone();
    if r.dcr_max {
        limits.push("DCR はデータシートの最大値です。実物はこれより少し小さいことが多いです。".into());
    }
    limits.push(tolerance_note(r.tol_pct, t.rp.is_none()));
    let mut rows = vec![];
    if let Some(dcr) = r.dcr_ohm {
        rows.push(json!({"name": "DCR", "value": format!("{} mΩ{}", g(dcr * 1000.0), if r.dcr_max { " 以下" } else { "" }), "condition": if r.dcr_max { "最大" } else { "typ" }}));
    }
    if let Some(i) = r.i_rms {
        rows.push(json!({"name": "定格電流 (Irms)", "value": format!("{} A", g(i)), "condition": format!("温度上昇 {} ℃", g(s.rise_c))}));
    }
    if let Some(i) = r.i_sat {
        rows.push(json!({"name": "飽和電流 (Isat)", "value": format!("{} A", g(i)), "condition": format!("インダクタンスが {drop_pct:.0} % 下がる")}));
    }
    if let Some(f) = r.srf_hz {
        rows.push(json!({"name": "自己共振周波数", "value": format!("{} MHz", g(f / 1e6)), "condition": "typ"}));
    }
    if let (Some(q), Some(f), Some(rp)) = (r.q, r.q_hz, t.rp) {
        rows.push(json!({"name": "Q", "value": g(q), "condition": format!("{} MHz (コアの損失 {}Ω を並列に)", g(f / 1e6), passive::eng(rp))}));
    }
    rows.push(json!({"name": "使える温度", "value": format!("{}〜{} ℃", g(s.temp[0]).replace('-', "−"), g(s.temp[1])), "condition": "自分の温度上昇を含めて"}));
    let x = s.pad_pitch / 2.0;
    let part = json!({
        "name": r.part,
        "category": "コイル",
        "description": desc,
        "datasheet": s.datasheet,
        "prefix": "L",
        "value": value,
        "pins": [{"number": "1", "name": "1", "side": "left"}, {"number": "2", "name": "2", "side": "right"}],
        "package": {"type": "explicit", "pads": [
            {"pin": "1", "x": -x, "y": 0.0, "shape": "rect", "w": s.pad_w, "h": s.pad_l, "drill": null, "slot": 0.0, "slot_v": false},
            {"pin": "2", "x": x, "y": 0.0, "shape": "rect", "w": s.pad_w, "h": s.pad_l, "drill": null, "slot": 0.0, "slot_v": false}
        ], "holes": []},
        "footprint_name": format!("L_{}_{}", s.maker, s.series),
        "height": s.height,
        "body": {"shape": "rect", "w": s.body_w, "h": s.body_d, "x": 0.0, "y": 0.0, "mark": "none", "mark_pin": ""},
        "sim": {
            "kind": "subckt",
            "element": "",
            "name": made.sim_name,
            "text": r.tol_pct.map_or_else(|| made.sim_text.clone(), |tol| spread_text(&made.sim_text, l, tol)),
            "pins": made.sim_pins,
            "params": {},
            "limits": limits,
            "origin": {"kind": "equivalent", "source": format!("{} {} のデータシート ({}) のインダクタンス・DCR・飽和電流・自己共振周波数{}", s.maker, s.series, s.source, if t.rp.is_some() { "・Q" } else { "" })}
        },
        "ratings": {
            "rows": rows,
            "coil": {"i_rms": r.i_rms, "i_sat": r.i_sat, "sat_drop": t.ldrop}
        },
        "glyph": "inductor"
    });
    serde_json::from_value(part).map_err(|e| err(&e.to_string()))
}

/// The model with the inductance's tolerance as a part-to-part spread of `L1` (`* spread`, the variation and worst-case
/// analyses only).
pub fn spread_text(text: &str, l_h: f64, tol_pct: f64) -> String {
    let body = text.trim_end_matches('\n').trim_end_matches(".ends").trim_end_matches('\n');
    let t = tol_pct / 100.0;
    format!("{body}\n* spread L1 {} {} インダクタンス (data sheet: ±{} %)\n.ends", passive::eng(l_h * (1.0 - t)), passive::eng(l_h * (1.0 + t)), g(tol_pct))
}

/// The note on the tolerance (and, without a Q, the core's losses).
pub fn tolerance_note(tol_pct: Option<f64>, no_core_loss: bool) -> String {
    let tol = tol_pct.map(|t| format!("インダクタンスの許容差 (±{} %) は、ばらつき・最悪ケースの解析でだけ入ります (ふだんの解析は公称の値)。", g(t))).unwrap_or_else(|| "インダクタンスの許容差は入れていません (表に無い)。".into());
    let core = if no_core_loss { "周波数による損失 (コアの損失) は入れていません。" } else { "" };
    format!("{tol}{core}定格電流と飽和電流は、過渡解析のあと「部品の定格」で電流と比べます。")
}

/// The part's file text, as the bundled parts are written (pretty JSON and a newline).
pub fn to_text(p: &PartDef) -> String {
    serde_json::to_string_pretty(p).unwrap_or_default() + "\n"
}

const BUNDLED: &[&str] = &[
    include_str!("../coils/SRN6045.coil.json"),
    include_str!("../coils/SRN4018.coil.json"),
    include_str!("../coils/SRR1260.coil.json"),
    include_str!("../coils/LQH3NPN.coil.json"),
    include_str!("../coils/VLS3015CX.coil.json"),
    include_str!("../coils/VLS5045EX.coil.json"),
];

#[cfg(test)]
mod tests {
    use super::*;

    fn row() -> Row {
        Row { part: "SRN6045-100M".into(), l_uh: 10.0, tol_pct: Some(20.0), dcr_ohm: Some(0.0586), dcr_max: true, i_rms: Some(2.5), i_sat: Some(3.0), srf_hz: Some(15e6), q: Some(17.0), q_hz: Some(2.52e6) }
    }

    /// Rewrites the bundled power inductors' models in place with the tolerance's spread (`spread_text`, `tolerance_note`),
    /// from what each file says: the inductance (`value`) and the tolerance in its description (" ±20 %"). Only the model's
    /// text and that note change: `cargo test -p part-lib refresh_bundled_inductors -- --ignored`
    #[test]
    #[ignore]
    fn refresh_bundled_inductors() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("examples");
        let mut done = 0;
        for e in std::fs::read_dir(&dir).unwrap() {
            let path = e.unwrap().path();
            let text = std::fs::read_to_string(&path).unwrap();
            let v: serde_json::Value = serde_json::from_str(&text).unwrap();
            let is_note = |x: &&str| x.starts_with("インダクタンスの許容差") && x.contains("は入れていません。定格電流と飽和電流は");
            let Some(old_note) = v["sim"]["limits"].as_array().and_then(|l| l.iter().filter_map(|x| x.as_str()).find(is_note)) else { continue };
            let desc = v["description"].as_str().unwrap();
            let tol: f64 = desc.split(" ±").nth(1).and_then(|t| t.split(" %").next()).unwrap().parse().unwrap();
            let l_h = v["value"].as_str().unwrap().strip_suffix('u').unwrap().parse::<f64>().unwrap() * 1e-6;
            let old_model = v["sim"]["text"].as_str().unwrap();
            let esc = |s: &str| serde_json::to_string(s).unwrap();
            let new_note = tolerance_note(Some(tol), old_note.contains("コアの損失"));
            let out = text.replace(&esc(old_model), &esc(&spread_text(old_model, l_h, tol))).replace(&esc(old_note), &esc(&new_note));
            std::fs::write(&path, out).unwrap();
            done += 1;
        }
        eprintln!("{done} inductors");
    }

    /// Bourns SRN6045-100M: the model carries the DCR, the saturation and the winding's capacitance, the ratings the
    /// currents, the pads the recommended layout; the bundled part is what `make` writes.
    #[test]
    fn the_bundled_srn6045_parts_are_made_from_their_rows() {
        let s = Series::for_part("SRN6045-100M").unwrap();
        let p = make(&s, &row()).unwrap();
        let sim = p.sim.as_ref().unwrap();
        assert!(sim.text.contains("Rdcr 1 n_dcr 58.6m") && sim.text.contains("ISAT=3.0000e0 LDROP=0.300"), "{}", sim.text);
        let coil = p.ratings.as_ref().unwrap().coil.as_ref().unwrap();
        assert_eq!((coil.i_rms, coil.i_sat, coil.sat_drop), (Some(2.5), Some(3.0), 0.3));
        let bundled = crate::EXAMPLES.iter().find(|e| e.0 == "SRN6045-100M").unwrap().1;
        assert_eq!(to_text(&p), bundled.replace("\r\n", "\n"));
        assert!(s.bundle.iter().all(|b| crate::EXAMPLES.iter().any(|e| e.0 == b)), "every bundled SRN6045 part is in EXAMPLES");
    }

    /// SRN4018 (4 mm, 1.88 mm tall) and SRR1260 (12.5 mm, shielded): rows typed from their data sheets' tables make the
    /// bundled parts byte for byte, and every series lists only bundled parts.
    #[test]
    fn the_smaller_and_bigger_series_are_made_from_their_rows() {
        let rows = [
            Row { part: "SRN4018-4R7M".into(), l_uh: 4.7, tol_pct: Some(20.0), dcr_ohm: Some(0.084), dcr_max: true, i_rms: Some(1.9), i_sat: Some(2.0), srf_hz: Some(35e6), q: Some(12.0), q_hz: Some(7.96e6) },
            Row { part: "SRR1260-100M".into(), l_uh: 10.0, tol_pct: Some(20.0), dcr_ohm: Some(0.020), dcr_max: true, i_rms: Some(5.5), i_sat: Some(5.5), srf_hz: Some(21e6), q: Some(32.0), q_hz: Some(2.52e6) },
            // TDK: no tolerance column (the letter N of the part number: ±30 %), no SRF; the max. currents
            Row { part: "VLS5045EX-1R0N".into(), l_uh: 1.0, dcr_ohm: Some(0.015), i_rms: Some(5.1), i_sat: Some(8.9), q_hz: Some(100e3), ..Default::default() },
            Row { part: "VLS3015CX-100M-1".into(), l_uh: 10.0, dcr_ohm: Some(0.287), dcr_max: true, i_rms: Some(1.17), i_sat: Some(0.92), q_hz: Some(1e6), ..Default::default() },
        ];
        let tdk = Series::named("VLS5045EX").unwrap();
        assert_eq!((tdk.tol_of("VLS5045EX-1R0N"), tdk.tol_of("VLS5045EX-100M"), tdk.tol_of("VLS5045EX")), (Some(30.0), Some(20.0), None));
        for r in rows {
            let s = Series::for_part(&r.part).unwrap();
            let bundled = crate::EXAMPLES.iter().find(|e| e.0 == r.part).unwrap().1;
            assert_eq!(to_text(&make(&s, &r).unwrap()), bundled.replace("\r\n", "\n"), "{}", r.part);
        }
        for s in Series::bundled() {
            assert!(s.bundle.iter().all(|b| crate::EXAMPLES.iter().any(|e| e.0 == b)), "{}: every bundled part is in EXAMPLES", s.series);
        }
        assert_eq!(Series::bundled().len(), 6);
    }

    /// Murata LQH3NPN_JR, typed from its specification sheet: every row makes its bundled part, the rows hold the table's
    /// ratings (10 µH: 0.288 Ω max, 1.2 A heating, 0.81 A by the inductance's change), and a part number with its
    /// packaging letter finds its row.
    #[test]
    fn the_typed_murata_rows_make_the_bundled_parts() {
        let s = Series::named("LQH3NPN").unwrap();
        assert_eq!(s.rows.len(), 12);
        assert_eq!(s.bundle.len(), s.rows.len());
        let r = s.row("LQH3NPN100MJRL").unwrap();
        assert_eq!((r.l_uh, r.dcr_ohm, r.i_rms, r.i_sat, r.srf_hz), (10.0, Some(0.288), Some(1.2), Some(0.81), Some(30e6)));
        for r in &s.rows {
            let bundled = crate::EXAMPLES.iter().find(|e| e.0 == r.part).unwrap_or_else(|| panic!("{} in EXAMPLES", r.part)).1;
            assert_eq!(to_text(&make(&s, r).unwrap()), bundled.replace("\r\n", "\n"), "{}", r.part);
        }
    }

    /// Writes the bundled parts of the series whose rows are typed in their `*.coil.json`:
    /// `cargo test -p part-lib write_typed_coils -- --ignored`
    #[test]
    #[ignore]
    fn write_typed_coils() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("examples");
        for s in Series::bundled().into_iter().filter(|s| !s.rows.is_empty()) {
            for r in &s.rows {
                std::fs::write(dir.join(format!("{}.part.json", r.part)), to_text(&make(&s, r).unwrap())).unwrap();
            }
        }
    }

    #[test]
    fn a_series_without_its_land_pattern_says_so() {
        let s = Series { series: "X".into(), ..Default::default() };
        assert!(make(&s, &row()).unwrap_err().contains("推奨のランド"));
    }
}
