//! Power inductors made from a maker's lineup table: one row per part number (inductance, tolerance, DCR, the heating
//! and the saturation currents, the self-resonant frequency; read by `datasheet::lineup::inductor`) and what holds for
//! the whole series (body, recommended land pattern, how far the inductance has fallen at Isat, temperatures), written
//! once in a `*.coil.json` (`crates/part-lib/coils/`). The model is the chip part's inductor (`passive`): DCR in
//! series, the saturation as L / (1 + (I / i0)²) through Isat, the winding's capacitance from the SRF. The rated
//! currents go into `ratings.coil`, which a transient run checks (`sim_core::ripple_reports`).
//!
//! Series whose whole table is kept in their file (`DRUMS`: Bourns' radial leaded RLB coils, Murata's wire-wound LQW coils for radio
//! frequencies; the rows are read by `tools/table.py`) are one row of the parts list with a drum of the values: their parts are made
//! when the library is read and are not files.

use crate::PartDef;
use crate::drumfam::{Family, Member};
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
    /// What the part is called ("足つきコイル"); empty: "パワーインダクタ".
    #[serde(skip_serializing_if = "String::is_empty")]
    pub kind: String,
    /// The size in the parts list ("0402 (1005)"), for a series with a drum.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub size: String,
    pub datasheet: String,
    /// The data sheet as named in the part.
    pub source: String,
    pub checked: String,
    /// Operating temperature range (°C), the part's own rise included.
    pub temp: [f64; 2],
    /// How far the inductance has fallen at Isat (0.3 = 30 %).
    pub sat_drop: f64,
    /// The temperature rise at the rated rms current (°C); 0: the data sheet does not say.
    pub rise_c: f64,
    /// Body (mm): width across the pads, depth along them, height.
    pub body_w: f64,
    pub body_d: f64,
    pub height: f64,
    /// Recommended land pattern (mm): each pad's width (across) and length, and the distance between the pads' centres.
    pub pad_w: f64,
    pub pad_l: f64,
    pub pad_pitch: f64,
    /// A coil with leads: the distance between them and their diameter (mm). The body is then round (`body_w` across) and the pads
    /// are holes; `pad_w`, `pad_l` and `pad_pitch` are not used.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lead: Option<[f64; 2]>,
    /// The table's self-resonant frequencies are minima.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub srf_min: bool,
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
    /// The leads where they are not the series' (pitch, diameter, mm).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lead: Option<[f64; 2]>,
}

/// The series with a drum (`DRUMS`), read once.
pub fn drums() -> &'static [Series] {
    static ALL: std::sync::OnceLock<Vec<Series>> = std::sync::OnceLock::new();
    ALL.get_or_init(|| DRUMS.iter().filter_map(|t| serde_json::from_str(t).ok()).collect())
}

/// Every part of the series with a drum (made once).
pub fn bundled_parts() -> &'static [PartDef] {
    static PARTS: std::sync::OnceLock<Vec<PartDef>> = std::sync::OnceLock::new();
    PARTS.get_or_init(|| drums().iter().flat_map(|s| s.rows.iter().filter_map(move |r| make(s, r).ok())).collect())
}

/// The series with a drum as families of the parts list: one drum of the values, with the rated current.
pub fn families() -> Vec<Family> {
    drums()
        .iter()
        .map(|s| {
            let row = |r: &Row| (Member { name: r.part.clone(), key: r.l_uh, label: format!("{} ({})", henry(r.l_uh), amps(r.i_rms.unwrap_or(0.0))) }, r.part.clone());
            let (members, middle) = crate::drumfam::order(s.rows.iter().map(row).collect());
            // the value looked for first: 100 µH of the leaded ones, 10 nH of the radio frequency ones
            let usual = if s.lead.is_some() { 100.0 } else { 0.01 };
            let ends = [members.first(), members.last()].map(|m| m.map_or(String::new(), |m| henry(m.key)));
            Family {
                maker: if s.maker == "Murata" { "村田製作所".into() } else { s.maker.clone() },
                series: s.series.clone(),
                kind: format!("{} ({})", s.kind, s.feature),
                size: s.size.clone(),
                default: members.iter().find(|m| m.key == usual).map_or(middle, |m| m.name.clone()),
                range: format!("インダクタンス ({}〜{})", ends[0], ends[1]),
                members,
                drum: "インダクタンス (定格電流)",
                drum_tip: "コイルの値と、かっこ内は流し続けてよい電流。同じ大きさなら、値が大きいほど線が細く長くなり、抵抗が増えて流せる電流が減ります。ホイール・上下のドラッグ・上下の行のクリックで回します",
                search: if s.lead.is_some() { "コイル インダクタ inductor リード 足つき ラジアル DIP ブレッドボード チョーク" } else { "コイル インダクタ inductor RF 高周波 アンテナ 整合 マッチング 無線 チップ" },
            }
        })
        .collect()
}

/// An inductance as a drum and a description show it: "10 nH", "100 µH", "4.7 mH".
fn henry(uh: f64) -> String {
    let (v, unit) = if uh < 0.5 { (uh * 1e3, "nH") } else if uh < 1000.0 { (uh, "µH") } else { (uh / 1e3, "mH") };
    format!("{} {unit}", g(v))
}

fn amps(a: f64) -> String {
    if a >= 1.0 { format!("{} A", g(a)) } else { format!("{} mA", g(a * 1e3)) }
}

/// A winding's resistance: "58.6 mΩ", "24 Ω" (a leaded coil of many turns).
fn ohms(r: f64) -> String {
    if r >= 10.0 { format!("{} Ω", g(r)) } else { format!("{} mΩ", g(r * 1000.0)) }
}

impl Series {
    /// The bundled series' tables (`crates/part-lib/coils/`).
    pub fn bundled() -> Vec<Series> {
        BUNDLED.iter().filter_map(|t| serde_json::from_str(t).ok()).collect()
    }

    /// The bundled series whose name the part number starts with ("SRN6045-100M").
    pub fn for_part(part: &str) -> Option<Series> {
        let up = part.to_ascii_uppercase();
        Series::bundled().into_iter().chain(drums().iter().cloned()).find(|s| !s.series.is_empty() && up.starts_with(&s.series.to_ascii_uppercase()))
    }

    pub fn named(name: &str) -> Option<Series> {
        Series::bundled().into_iter().chain(drums().iter().cloned()).find(|s| s.series.eq_ignore_ascii_case(name.trim()))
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
    let lead = r.lead.or(s.lead);
    if lead.is_none() && !(s.body_w > 0.0 && s.pad_w > 0.0 && s.pad_l > 0.0 && s.pad_pitch > 0.0) {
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
    let kind = if s.kind.is_empty() { "パワーインダクタ" } else { &s.kind };
    let mut desc = format!("{} {} {kind} ({}) {}", s.maker, s.series, s.feature, henry(r.l_uh));
    // (a series that is ours to say nothing of the rise: Bourns RLB9012 names only the inductance's fall)
    let rise = if s.rise_c > 0.0 { format!("温度上昇 {} ℃", g(s.rise_c)) } else { "データシートの最大".into() };
    let srf_word = if s.srf_min { " 以上" } else { "" };
    if let Some(tol) = r.tol_pct {
        desc += &format!(" ±{} %", g(tol));
    }
    desc += "。";
    if let Some(dcr) = r.dcr_ohm {
        desc += &format!("DCR {}{}", ohms(dcr), if r.dcr_max { " 以下" } else { " (typ)" });
    }
    if let Some(i) = r.i_rms {
        desc += &format!("、定格電流 {} A ({rise})", g(i));
    }
    if let Some(i) = r.i_sat {
        desc += &format!("、飽和電流 {} A (インダクタンスが {:.0} % 下がる電流)", g(i), drop_pct);
    }
    if let Some(f) = r.srf_hz {
        desc += &format!("、自己共振周波数 {} MHz{srf_word}", g(f / 1e6));
    }
    if let Some([pitch, wire]) = lead {
        desc += &format!("。本体 φ{} × 高さ {} mm、足の間隔 {} mm (足の太さ {} mm)。{}{} で確かめた ({})", g(s.body_w), g(s.height), g(pitch), g(wire), s.order_note, s.source, s.checked);
    } else {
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
    }
    let mut limits = made.limits.clone();
    if kind.starts_with("高周波") {
        // no magnetic core to saturate or to lose power in: the resistance across the part stands for the wire's skin effect
        for l in &mut limits {
            if l.starts_with("コアの損失は") {
                *l = format!(
                    "Q は、データシートの最小値 ({} MHz) になるように、両端の間に抵抗を入れて表します (実物では線の表皮効果による損失)。それより低い周波数では実物より Q が高めに出て、実物の Q は表の最小値より大きいのがふつうです。",
                    g(r.q_hz.unwrap_or(0.0) / 1e6)
                );
            } else if l.starts_with("電流が大きいと起こる磁気飽和") {
                *l = "電流によるインダクタンスの変化は扱いません (定格電流で ±10 % 以内)。".into();
            }
        }
    }
    if s.srf_min && r.srf_hz.is_some() {
        limits.push("自己共振周波数はデータシートの最小値です。並列容量は、実物では計算より小さいことが多いです。".into());
    }
    if r.dcr_max {
        limits.push("DCR はデータシートの最大値です。実物はこれより少し小さいことが多いです。".into());
    }
    limits.push(tolerance_note(r.tol_pct, t.rp.is_none()));
    let mut rows = vec![];
    if let Some(dcr) = r.dcr_ohm {
        rows.push(json!({"name": "DCR", "value": format!("{}{}", ohms(dcr), if r.dcr_max { " 以下" } else { "" }), "condition": if r.dcr_max { "最大" } else { "typ" }}));
    }
    if let Some(i) = r.i_rms {
        rows.push(json!({"name": "定格電流 (Irms)", "value": format!("{} A", g(i)), "condition": rise}));
    }
    if let Some(i) = r.i_sat {
        rows.push(json!({"name": "飽和電流 (Isat)", "value": format!("{} A", g(i)), "condition": format!("インダクタンスが {drop_pct:.0} % 下がる")}));
    }
    if let Some(f) = r.srf_hz {
        rows.push(json!({"name": "自己共振周波数", "value": format!("{} MHz{srf_word}", g(f / 1e6)), "condition": if s.srf_min { "最小" } else { "typ" }}));
    }
    if let (Some(q), Some(f), Some(rp)) = (r.q, r.q_hz, t.rp) {
        rows.push(json!({"name": "Q", "value": g(q), "condition": format!("{} MHz (コアの損失 {}Ω を並列に)", g(f / 1e6), passive::eng(rp))}));
    }
    rows.push(json!({"name": "使える温度", "value": format!("{}〜{} ℃", g(s.temp[0]).replace('-', "−"), g(s.temp[1])), "condition": "自分の温度上昇を含めて"}));
    let up = |v: f64| (v * 10.0 - 1e-9).ceil() / 10.0;
    let pad = |pin: &str, side: f64| match lead {
        Some([pitch, wire]) => {
            let drill = up(wire + crate::thru_hole::HOLE_CLEARANCE);
            let ring = up(drill + 2.0 * crate::thru_hole::ANNULAR_RING);
            json!({"pin": pin, "x": side * pitch / 2.0, "y": 0.0, "shape": "circle", "w": ring, "h": ring, "drill": drill, "slot": 0.0, "slot_v": false})
        }
        None => json!({"pin": pin, "x": side * s.pad_pitch / 2.0, "y": 0.0, "shape": "rect", "w": s.pad_w, "h": s.pad_l, "drill": null, "slot": 0.0, "slot_v": false}),
    };
    let footprint = match r.lead {
        Some([pitch, wire]) => format!("L_{}_{}_P{}_D{}", s.maker, s.series, g(pitch), g(wire)),
        None => format!("L_{}_{}", s.maker, s.series),
    };
    let part = json!({
        "name": r.part,
        "category": "コイル",
        "description": desc,
        "datasheet": s.datasheet,
        "prefix": "L",
        "value": value,
        "pins": [{"number": "1", "name": "1", "side": "left"}, {"number": "2", "name": "2", "side": "right"}],
        "package": {"type": "explicit", "pads": [
            pad("1", -1.0),
            pad("2", 1.0)
        ], "holes": []},
        "footprint_name": footprint,
        "height": s.height,
        "body": {"shape": if lead.is_some() { "circle" } else { "rect" }, "w": s.body_w, "h": s.body_d, "x": 0.0, "y": 0.0, "mark": "none", "mark_pin": ""},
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

/// The series with a drum: their tables whole.
const DRUMS: &[&str] = &[
    include_str!("../coils/RLB0608.coil.json"),
    include_str!("../coils/RLB0712.coil.json"),
    include_str!("../coils/RLB0812.coil.json"),
    include_str!("../coils/RLB0912.coil.json"),
    include_str!("../coils/RLB0914.coil.json"),
    include_str!("../coils/RLB9012.coil.json"),
    include_str!("../coils/RLB1014.coil.json"),
    include_str!("../coils/RLB1314.coil.json"),
    include_str!("../coils/LQW15AN.coil.json"),
    include_str!("../coils/LQW18AN.coil.json"),
];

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
        Row { part: "SRN6045-100M".into(), l_uh: 10.0, tol_pct: Some(20.0), dcr_ohm: Some(0.0586), dcr_max: true, i_rms: Some(2.5), i_sat: Some(3.0), srf_hz: Some(15e6), q: Some(17.0), q_hz: Some(2.52e6), ..Default::default() }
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
            Row { part: "SRN4018-4R7M".into(), l_uh: 4.7, tol_pct: Some(20.0), dcr_ohm: Some(0.084), dcr_max: true, i_rms: Some(1.9), i_sat: Some(2.0), srf_hz: Some(35e6), q: Some(12.0), q_hz: Some(7.96e6), ..Default::default() },
            Row { part: "SRR1260-100M".into(), l_uh: 10.0, tol_pct: Some(20.0), dcr_ohm: Some(0.020), dcr_max: true, i_rms: Some(5.5), i_sat: Some(5.5), srf_hz: Some(21e6), q: Some(32.0), q_hz: Some(2.52e6), ..Default::default() },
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

    /// The series with a drum: every row of every table makes a part without a fault, with holes for a leaded one.
    #[test]
    fn every_row_of_the_drums_makes_a_part() {
        let rows: usize = drums().iter().map(|s| s.rows.len()).sum();
        assert_eq!((drums().len(), rows, bundled_parts().len()), (10, 377, 377));
        for p in bundled_parts() {
            assert!(!p.has_errors(), "{}: {:?}", p.name, p.validate());
        }
        let part = |n: &str| bundled_parts().iter().find(|p| p.name == n).unwrap();
        let p = part("RLB0914-101KL");
        let text = &p.sim.as_ref().unwrap().text;
        assert!(text.contains("Rdcr 1 n_dcr 280m") && text.contains("ISAT=2.1000e0 LDROP=0.100"), "{text}");
        assert!(p.description.contains("足つきコイル") && p.description.contains("足の間隔 5 mm"), "{}", p.description);
        assert!(part("RLB1014-103KL").description.contains("10 mH ±10 %。DCR 32 Ω 以下"), "{}", part("RLB1014-103KL").description);
        // the RLB1314's leads: 9 mm apart up to 47 µH, 7 mm above
        assert_ne!(part("RLB1314-470KL").footprint_name, part("RLB1314-680KL").footprint_name);
        let rf = part("LQW15AN10NJ00D");
        assert!(rf.description.contains("高周波用チップコイル (巻線) 10 nH ±5 %") && !rf.sim.as_ref().unwrap().limits.join("").contains("コアの損失は、"), "{}", rf.description);
        assert_eq!(Series::for_part("RLB9012-101KL").map(|s| s.series), Some("RLB9012".into()));
    }

    #[test]
    fn a_series_without_its_land_pattern_says_so() {
        let s = Series { series: "X".into(), ..Default::default() };
        assert!(make(&s, &row()).unwrap_err().contains("推奨のランド"));
    }
}
