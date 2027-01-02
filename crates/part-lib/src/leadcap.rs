//! Leaded (radial) multilayer ceramic capacitors made from the makers' tables (`leadcaps/*.leadcap.json`): one row per part
//! number with its capacitance, rated voltage, temperature characteristic and dimensions. KEMET Goldmax (X7R and C0G) and
//! Murata RDE, for a breadboard, a universal board or hand soldering. Like the chip series (`mlcc.rs`) the parts are made
//! when the library is read, and each temperature characteristic is one family with drums (`capfamily`).
//!
//! The model is `Resr` + `Lesl` + the capacitor. ESR (by capacitance) and ESL (one value: it is the leads') are read off the
//! impedance curves of Murata's catalog, which the KEMET parts borrow. Neither maker's sheet has a DC bias curve, so a class
//! 2 part keeps its nominal capacitance and says so (`no_bias`).

use crate::PartDef;
use serde::{Deserialize, Serialize};
use serde_json::json;

/// A maker's series of leaded capacitors.
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Series {
    pub maker: String,
    pub series: String,
    /// What the series is ("足つき (一般用)").
    pub feature: String,
    pub datasheet: String,
    /// The data sheet, its revision and the pages read.
    pub source: String,
    pub checked: String,
    /// What to know before ordering (the letters for tape).
    pub order_note: String,
    /// What each temperature characteristic is ("X7R" → "−55〜125 ℃ で ±15 %").
    pub dielectrics: Vec<(String, String)>,
    /// The temperature characteristics shown as one family in the parts list.
    pub families: Vec<Vec<String>>,
    /// The inductance of the body and the leads (nH).
    pub esl_nh: f64,
    /// Per temperature characteristic, the lowest |Z| (mΩ) by capacitance (pF, rising).
    pub esr: Vec<(String, Vec<(f64, f64)>)>,
    /// Where ESR and ESL are from, in the description and the notes.
    pub z_note: String,
    /// Why a class 2 part has no DC bias. Empty: the series has no class 2 part.
    #[serde(default)]
    pub no_bias: String,
    /// The part numbers shown first for each family.
    #[serde(default)]
    pub bundle: Vec<String>,
    pub rows: Vec<Row>,
}

/// One part number: (part, capacitance pF, tolerance as printed, rated voltage V, temperature characteristic, the leads'
/// spacing, the body's largest length, thickness and height above the board, the leads' diameter (mm)).
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Row(pub String, pub f64, pub String, pub f64, pub String, pub f64, pub f64, pub f64, pub f64, pub f64);

impl Row {
    pub fn cap_uf(&self) -> f64 {
        self.1 * 1e-6
    }
    /// As the drum shows it, like a film capacitor's: "5: 2.5×6×4" (spacing: thickness × height × length).
    pub fn size(&self) -> String {
        format!("{}: {}×{}×{}", g(self.5), g(self.7), g(self.8), g(self.6))
    }
    fn class1(&self) -> bool {
        matches!(self.4.as_str(), "C0G" | "U2J")
    }
    /// The tolerance as a fraction of the capacitance.
    fn tol_frac(&self) -> Option<f64> {
        let t = self.2.trim_start_matches('±');
        match t.strip_suffix('%') {
            Some(p) => p.parse::<f64>().ok().map(|x| x / 100.0),
            None => t.strip_suffix("pF").and_then(|p| p.parse::<f64>().ok()).map(|x| x / self.1),
        }
    }
}

impl Series {
    pub fn dielectric_text(&self, d: &str) -> &str {
        self.dielectrics.iter().find(|(n, _)| n == d).map_or("", |(_, t)| t)
    }

    /// The lowest |Z| (mΩ) of a capacitance: along the figure's points in log-log, the end points' value beyond them.
    pub fn esr_mohm(&self, diel: &str, pf: f64) -> Option<f64> {
        let t = &self.esr.iter().find(|(d, _)| d == diel)?.1;
        let (first, last) = (t.first()?, t.last()?);
        if pf <= first.0 {
            return Some(first.1);
        }
        let Some(w) = t.windows(2).find(|w| pf <= w[1].0) else { return Some(last.1) };
        let k = (pf / w[0].0).ln() / (w[1].0 / w[0].0).ln();
        let z = w[0].1 * (w[1].1 / w[0].1).powf(k);
        format!("{z:.1e}").parse().ok()
    }
}

const BUNDLED: &[&str] = &[include_str!("../leadcaps/RDE.leadcap.json"), include_str!("../leadcaps/GOLDMAX-X7R.leadcap.json"), include_str!("../leadcaps/GOLDMAX-C0G.leadcap.json")];

/// The bundled series (a file that does not read is a bug: the test reads them all).
pub fn bundled() -> &'static [Series] {
    static S: std::sync::OnceLock<Vec<Series>> = std::sync::OnceLock::new();
    S.get_or_init(|| BUNDLED.iter().filter_map(|t| serde_json::from_str(t).ok()).collect())
}

/// Every part of the bundled series (made once).
pub fn bundled_parts() -> &'static [PartDef] {
    static PARTS: std::sync::OnceLock<Vec<PartDef>> = std::sync::OnceLock::new();
    PARTS.get_or_init(|| bundled().iter().flat_map(|s| s.rows.iter().filter_map(move |r| make(s, r).ok())).collect())
}

/// Like C's "%g" for the numbers of a data sheet.
fn g(x: f64) -> String {
    let s = format!("{x:.3}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

fn up(v: f64, step: f64) -> f64 {
    (((v / step) - 1e-9).ceil() * step * 1000.0).round() / 1000.0
}

/// The part of one row.
pub fn make(s: &Series, r: &Row) -> Result<PartDef, String> {
    let Row(name, pf, tol_text, volts, diel, pitch, l, t, h, lead) = r;
    let err = |what: &str| format!("{name}: {what}");
    let tol = r.tol_frac().ok_or_else(|| err(&format!("許容差「{tol_text}」が読めません")))?;
    let esr = s.esr_mohm(diel, *pf).ok_or_else(|| err(&format!("{diel} の ESR の表がありません")))?;
    let c = pf * 1e-12;
    let value = crate::passive::eng(c);
    let cap = crate::mlcc::cap_text(*pf);
    let f0 = 1.0 / (2.0 * std::f64::consts::PI * (s.esl_nh * 1e-9 * c).sqrt()) / 1e6;
    let f0 = if f0 >= 10.0 { format!("{f0:.0}") } else { format!("{f0:.1}") };
    // (the lead's diameter is 0.05 to 0.1 mm more at the most)
    let drill = up(lead + 0.05 + crate::thru_hole::HOLE_CLEARANCE, 0.1);
    let pad = up(drill + 2.0 * crate::thru_hole::ANNULAR_RING, 0.1);
    let hole = |pin: &str, x: f64, shape: &str| json!({"pin": pin, "x": x, "y": 0.0, "shape": shape, "w": pad, "h": pad, "drill": drill, "slot": 0.0, "slot_v": false});
    let bias = if r.class1() { format!("温度補償用 ({diel}) なので、直流電圧で容量がほとんど変わりません。") } else { s.no_bias.clone() };
    let use_for = match diel.as_str() {
        "C0G" => "発振・フィルタ・タイミングのように、容量が変わると困る所に",
        "U2J" => "スナバや共振のように、損失の小ささと高い耐圧が要る所に",
        _ => "IC の電源のバイパスや、高い周波数の雑音を取る所に",
    };
    let desc = format!(
        "{maker} {series} 積層セラミックコンデンサ (足つき) {cap} {tol} {v} V {diel}。{use_for}。足の間隔 {p} mm、本体は最大で {l} × {t} × {h} mm (長さ × 厚さ × 基板からの高さ)。極性はありません。{bias}ESR 約 {esr} mΩ・ESL 約 {esl} nH (自己共振 約 {f0} MHz): ESL はほとんどが足のぶんで、チップの 10 倍ほどあります。足は短く切って挿します。穴径 {drill} mm・パッド径 {pad} mm は足の径 {lead} mm からの目安 (メーカーの推奨ではない)。{order}{source} で確かめた ({checked})",
        maker = s.maker,
        series = s.series,
        tol = tol_text.replace('%', " %").replace("pF", " pF"),
        v = g(*volts),
        p = g(*pitch),
        l = g(*l),
        t = g(*t),
        h = g(*h),
        esr = g(esr),
        esl = g(s.esl_nh),
        drill = g(drill),
        pad = g(pad),
        lead = g(*lead),
        order = s.order_note,
        source = s.source,
        checked = s.checked,
    );
    let model = format!(
        ".subckt {name} 1 2\nLesl 1 n_l {}n\nResr n_l n_c {}m\nC1 n_c 2 {value}\n* spread C1 {} {} 容量 (data sheet: {tol_text})\n.ends",
        g(s.esl_nh),
        g(esr),
        crate::passive::eng(c * (1.0 - tol)),
        crate::passive::eng(c * (1.0 + tol)),
    );
    let part = json!({
        "name": name,
        "category": "コンデンサ",
        "description": desc,
        "datasheet": s.datasheet,
        "prefix": "C",
        "value": value,
        "pins": [{"number": "1", "name": "1", "side": "left"}, {"number": "2", "name": "2", "side": "right"}],
        "package": {"type": "explicit", "pads": [hole("1", -pitch / 2.0, "rect"), hole("2", pitch / 2.0, "circle")], "holes": []},
        "footprint_name": format!("C_Disc_L{}_W{}_P{}", g(*l), g(*t), g(*pitch)),
        "height": h,
        "body": {"shape": "rect", "w": l, "h": t, "x": 0.0, "y": 0.0},
        "sim": {
            "kind": "subckt",
            "element": "",
            "name": name,
            "text": model,
            "pins": ["1", "2"],
            "params": {},
            "limits": [
                bias,
                format!("ESR {} mΩ と ESL {} nH は、{}です。足を短く切って挿すと、ESL はこれより小さくなります。", g(esr), g(s.esl_nh), s.z_note),
                format!("容量の許容差 ({tol_text}) は、ばらつき・最悪ケースの解析でだけ入ります (ふだんの解析は公称の容量)。温度による変化 ({diel}: {}) はモデルに入れていません。", s.dielectric_text(diel)),
                "直流の耐圧を超える電圧は、シミュレーションでは止まりません。定格電圧を守ってください。",
            ],
            "origin": {"kind": "equivalent", "source": format!("{}。ESR と ESL は{}", s.source, s.z_note)}
        },
        "ratings": {"v_max": volts, "rows": [
            {"name": "容量", "value": cap, "condition": tol_text},
            {"name": "温度特性", "value": diel, "condition": s.dielectric_text(diel)},
            {"name": "定格電圧", "value": format!("{} V", g(*volts)), "condition": "直流"},
            {"name": "DC バイアス", "value": if r.class1() { "ほぼ 0 %" } else { "入れていない" }, "condition": if r.class1() { "温度補償用" } else { "データシートに曲線が無い" }},
            {"name": "ESR", "value": format!("約 {} mΩ", g(esr)), "condition": format!("自己共振 約 {f0} MHz で")},
            {"name": "ESL", "value": format!("約 {} nH", g(s.esl_nh)), "condition": "足を含む"},
        ]},
        "glyph": "capacitor"
    });
    serde_json::from_value(part).map_err(|e| err(&e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The capacitance a part number says (pF): "104" → 100 000, "1R5" and KEMET's "159" → 1.5.
    fn coded(c: &str) -> f64 {
        let d = |s: &str| s.parse::<f64>().unwrap();
        match &c[1..2] {
            "R" => d(&c[..1]) + d(&c[2..]) / 10.0,
            _ if &c[2..] == "9" => d(&c[..2]) / 10.0,
            _ => d(&c[..2]) * 10f64.powi(c[2..].parse().unwrap()),
        }
    }

    /// Every row agrees with its part number (capacitance, voltage, temperature characteristic, the tolerance's letter),
    /// and makes a valid part with its pads apart.
    #[test]
    fn every_row_agrees_with_its_part_number() {
        assert_eq!(bundled().len(), BUNDLED.len(), "a table does not read");
        let mut names = std::collections::HashSet::new();
        for s in bundled() {
            for r in &s.rows {
                let n = r.0.as_str();
                let (cap, volts, diel, tol) = if s.series == "RDE" {
                    let v = match &n[5..7] { "1E" => 25.0, "1H" => 50.0, "2A" => 100.0, "2E" => 250.0, "2H" => 500.0, "2J" => 630.0, "3A" => 1000.0, x => panic!("{n}: {x}") };
                    (&n[7..10], v, match &n[3..5] { "5C" => "C0G", "7U" => "U2J", "R7" => "X7R", "C7" => "X7S", x => panic!("{n}: {x}") }, &n[10..11])
                } else {
                    let v = match &n[9..10] { "3" => 25.0, "5" => 50.0, "1" => 100.0, "A" => 250.0, x => panic!("{n}: {x}") };
                    (&n[5..8], v, if &n[10..11] == "G" { "C0G" } else { "X7R" }, &n[8..9])
                };
                assert!((coded(cap) / r.1 - 1.0).abs() < 1e-9 && volts == r.3 && diel == r.4, "{r:?}");
                let letter = match (r.2.as_str(), s.series.as_str()) { ("±5%", _) => "J", ("±10%", _) => "K", ("±20%", _) => "M", ("±0.25pF", _) => "C", ("±0.5pF", _) => "D", x => panic!("{n}: {x:?}") };
                assert_eq!(letter, tol, "{n}");
                assert!(crate::elcap::is_e6(r.1), "{n}");
                let p = make(s, r).unwrap_or_else(|e| panic!("{e}"));
                assert!(!p.has_errors(), "{n}: {:?}", p.validate());
                assert!(p.footprint().unwrap().tight_pads().is_empty(), "{n}");
                assert!(names.insert(n.to_string()), "{n} twice");
            }
            assert!(s.bundle.iter().all(|b| names.contains(b)), "{}", s.series);
        }
        assert_eq!(bundled_parts().len(), names.len());
    }

    /// ESR between the figure's points and beyond them, and what a 0.1 µF part says.
    #[test]
    fn a_leaded_bypass_capacitor_has_the_inductance_of_its_leads() {
        let s = &bundled()[0];
        assert_eq!(s.esr_mohm("X7R", 1e5), Some(51.0));
        assert_eq!(s.esr_mohm("X7R", 2.2e7), Some(31.0), "beyond the largest of the figure");
        let mid = s.esr_mohm("X7R", 1.5e5).unwrap();
        assert!(mid < 51.0 && mid > 40.0, "{mid}");
        let p = bundled_parts().iter().find(|p| p.name == "RDER71H104K0K1H03B").unwrap();
        assert!(p.sim.as_ref().unwrap().text.contains("Lesl 1 n_l 8.3n\nResr n_l n_c 51m\nC1 n_c 2 100n"), "{:?}", p.sim);
        assert!(p.description.contains("X7R・X7S の大きい容量は"), "{}", p.description);
        assert_eq!(p.capacitor_family(), Some("積層セラミック"));
        // the same capacitance for a breadboard (2.54 mm) and bent to 5.08 mm
        let pitch = |n: &str| bundled().iter().flat_map(|s| &s.rows).find(|r| r.0 == n).unwrap().5;
        assert_eq!((pitch("C315C104K5R5TA"), pitch("C317C104K5R5TA")), (2.54, 5.08));
    }
}
