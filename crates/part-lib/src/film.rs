//! Film capacitors with leads, made from a maker's ratings table: one row per part number (rated voltages, capacitance, box
//! size, lead spacing, dV/dt and, when the table has them, ESR, ESL and the rms current), copied with what holds for the whole
//! series into a `*.film.json` (`crates/part-lib/films/`). The model is ESL + ESR + C; a series whose table gives no ESR and ESL
//! takes them from the lowest points of its impedance figure (`Series::z_min`). The parts list shows a series as one row with
//! drums for the voltage, the capacitance and the box (`capfamily.rs`).

use crate::PartDef;
use serde::{Deserialize, Serialize};
use serde_json::json;

/// What holds for the whole series, and its rows (`*.film.json`).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Series {
    /// "WIMA"
    pub maker: String,
    /// "MKS2": the start of its part numbers.
    pub series: String,
    /// The dielectric, "ポリエステル (PET)".
    pub dielectric: String,
    /// What the series is for, in the part's description.
    pub feature: String,
    /// A safety capacitor's class and approvals ("X2 (IEC 60384-14 …)"): it is rated and listed by its AC voltage. Empty for the others.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub class: String,
    /// What to know when using it, after the numbers in the description.
    pub usage: String,
    pub datasheet: String,
    pub source: String,
    /// The day the values were checked against the data sheet.
    pub checked: String,
    /// Operating temperature range (°C).
    pub temp: [f64; 2],
    /// Above this (°C) the rated voltage falls by `derate_pct` per °C.
    pub rated_temp: f64,
    pub derate_pct: f64,
    /// The tolerance (± %) of the part numbers in `rows`, and how the others are written.
    pub tol_pct: f64,
    pub order_note: String,
    /// The highest tan δ as the data sheet gives it.
    pub tan_d: String,
    /// How the capacitance moves with the temperature, or that the data sheet does not say.
    pub temp_note: String,
    /// The lowest points of the impedance figure: (µF, Hz, Ohm), the smaller capacitance first. Between two of them the frequency
    /// and the impedance follow a straight line on logarithmic axes, as the figure draws them.
    #[serde(default)]
    pub z_min: Vec<(f64, f64, f64)>,
    /// The part shown for the series until another is picked.
    pub default: String,
    pub rows_note: String,
    pub rows: Vec<TableRow>,
}

/// A row as the file holds it: part number, then VDC, VAC, µF, thickness, height and length of the box, lead spacing, lead diameter
/// (mm), dV/dt (V/µs), ESR (mOhm, 100 kHz), ESL (nH), rms current (A, 100 kHz), thermal resistance (K/W); 0 where the table has none.
pub type TableRow = (String, [f64; 13]);

/// One part number of the table.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub part: String,
    pub vdc: f64,
    pub vac: f64,
    pub cap_uf: f64,
    pub t: f64,
    pub h: f64,
    pub l: f64,
    pub pitch: f64,
    pub lead: f64,
    pub dvdt: f64,
    pub esr: f64,
    pub esl: f64,
    pub i_rms: f64,
    pub rth: f64,
}

impl Row {
    /// The box as the list shows it: "間隔 5 (2.5×6.5×7.2)" is too long for a drum, so "5: 2.5×6.5×7.2" (spacing: T × H × L).
    pub fn size(&self) -> String {
        format!("{}: {}×{}×{}", g(self.pitch), g(self.t), g(self.h), g(self.l))
    }
}

const BUNDLED: &[&str] = &[include_str!("../films/MKS2.film.json"), include_str!("../films/R76.film.json"), include_str!("../films/MKP-X2.film.json"), include_str!("../films/MKP-Y2.film.json")];

/// The bundled series (`crates/part-lib/films/`).
pub fn bundled() -> &'static [Series] {
    static ALL: std::sync::OnceLock<Vec<Series>> = std::sync::OnceLock::new();
    ALL.get_or_init(|| BUNDLED.iter().filter_map(|t| serde_json::from_str(t).ok()).collect())
}

/// Every row of the bundled series as a part, made once when the library is read.
pub fn bundled_parts() -> &'static [PartDef] {
    static PARTS: std::sync::OnceLock<Vec<PartDef>> = std::sync::OnceLock::new();
    PARTS.get_or_init(|| bundled().iter().flat_map(|s| s.rows().into_iter().filter_map(move |r| make(s, &r).ok())).collect())
}

fn g(x: f64) -> String {
    let s = format!("{x:.5}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

fn up(v: f64, step: f64) -> f64 {
    (((v / step) - 1e-9).ceil() * step * 1000.0).round() / 1000.0
}

impl Series {
    /// The voltage the parts list sorts and shows a row by: the DC one, a safety capacitor's AC one.
    pub fn list_volts(&self, r: &Row) -> f64 {
        if self.class.is_empty() { r.vdc } else { r.vac }
    }

    pub fn rows(&self) -> Vec<Row> {
        self.rows
            .iter()
            .map(|(part, x)| {
                let [vdc, vac, cap_uf, t, h, l, pitch, lead, dvdt, esr, esl, i_rms, rth] = *x;
                let (esr, esl) = if esr > 0.0 { (esr / 1e3, esl / 1e9) } else { self.at_resonance(cap_uf).unwrap_or((0.0, 0.0)) };
                Row { part: part.clone(), vdc, vac, cap_uf, t, h, l, pitch, lead, dvdt, esr, esl, i_rms, rth }
            })
            .collect()
    }

    /// (ESR Ohm, ESL H) of a capacitance from the impedance figure's lowest points.
    fn at_resonance(&self, uf: f64) -> Option<(f64, f64)> {
        let w = self.z_min.windows(2).find(|w| uf <= w[1].0 * 1.001).or(self.z_min.windows(2).last())?;
        let k = (uf / w[0].0).ln() / (w[1].0 / w[0].0).ln();
        let at = |a: f64, b: f64| (a.ln() + k * (b / a).ln()).exp();
        let (f, z) = (at(w[0].1, w[1].1), at(w[0].2, w[1].2));
        Some((z, 1.0 / ((2.0 * std::f64::consts::PI * f).powi(2) * uf * 1e-6)))
    }
}

/// The part for a row of the table.
pub fn make(s: &Series, r: &Row) -> Result<PartDef, String> {
    if !(r.cap_uf > 0.0 && r.vdc > 0.0 && r.esr > 0.0 && r.esl > 0.0 && r.pitch > 0.0) {
        return Err(format!("{}: 容量・定格電圧・ESR・ESL・足の間隔のどれかがありません", r.part));
    }
    let name = r.part.to_ascii_uppercase();
    let from_figure = r.i_rms <= 0.0;
    let (esr, esl) = (crate::passive::eng(r.esr), crate::passive::eng(r.esl));
    let cap = crate::capfamily::cap_text(r.cap_uf);
    let value = crate::passive::eng(r.cap_uf * 1e-6);
    let drill = up(r.lead + 0.05 + crate::thru_hole::HOLE_CLEARANCE, 0.1);
    let pad = up(drill + 2.0 * crate::thru_hole::ANNULAR_RING, 0.1);
    let hole = |pin: &str, x: f64, shape: &str| json!({"pin": pin, "x": x, "y": 0.0, "shape": shape, "w": pad, "h": pad, "drill": drill, "slot": 0.0, "slot_v": false});
    let range = format!("{}〜{} ℃", g(s.temp[0]).replace('-', "−"), g(s.temp[1]));
    let volts = if s.class.is_empty() { format!("直流 {} V・交流 {} V", g(r.vdc), g(r.vac)) } else { format!("交流 {} V・直流 {} V (直流は連続の目安)", g(r.vac), g(r.vdc)) };
    let desc = format!(
        "{} {} {} フィルムコンデンサ {cap} ±{} % {volts} ({})。足の間隔 {} mm、本体 {} × {} × {} mm (長さ × 厚さ × 高さ)。極性はありません。{}。{}。穴径 {} mm・パッド径 {} mm は足の径 {} mm からの目安 (メーカーの推奨ではない)。{} で確かめた ({})",
        s.maker,
        s.series,
        s.dielectric,
        g(s.tol_pct),
        s.feature,
        g(r.pitch),
        g(r.l),
        g(r.t),
        g(r.h),
        s.usage,
        s.order_note,
        g(drill),
        g(pad),
        g(r.lead),
        s.source,
        s.checked
    );
    let mut rows = vec![
        json!({"name": "定格電圧", "value": volts, "condition": if s.derate_pct > 0.0 { format!("{} ℃まで。その上は 1 ℃ごとに {} % 下げる。交流は 50 Hz", g(s.rated_temp), g(s.derate_pct)) } else { "50・60 Hz".into() }}),
        json!({"name": "誘電体", "value": s.dielectric, "condition": ""}),
        json!({"name": "電圧の変わる速さ dV/dt", "value": format!("{} V/µs (最大)", g(r.dvdt)), "condition": format!("ピーク電流で {} A", g((r.dvdt * r.cap_uf * 10.0).round() / 10.0))}),
        json!({"name": "tanδ", "value": s.tan_d, "condition": "25 ℃ほど、最大"}),
        json!({"name": "ESR", "value": format!("{esr}Ω"), "condition": if from_figure { "共振点のインピーダンス (図、おおよその目安)" } else { "100 kHz、最大" }}),
        json!({"name": "ESL", "value": format!("{esl}H"), "condition": if from_figure { "共振周波数から" } else { "代表値" }}),
    ];
    if !s.class.is_empty() {
        rows.insert(1, json!({"name": "安全規格", "value": s.class, "condition": ""}));
    }
    if r.i_rms > 0.0 {
        rows.push(json!({"name": "流せる電流", "value": format!("{} A rms", g(r.i_rms)), "condition": "100 kHz・85 ℃、中の温度の上がり約 20 ℃まで"}));
        rows.push(json!({"name": "熱抵抗", "value": format!("{} K/W", g(r.rth)), "condition": "最大"}));
    }
    rows.push(json!({"name": "使える温度", "value": range, "condition": ""}));
    let model = format!(
        ".subckt {name} 1 2\nLesl 1 n_l {esl}\nResr n_l n_c {esr}\nC1 n_c 2 {value}\n* spread C1 {} {} 容量 (data sheet: ±{} %)\n.ends",
        crate::passive::eng(r.cap_uf * 1e-6 * (1.0 - s.tol_pct / 100.0)),
        crate::passive::eng(r.cap_uf * 1e-6 * (1.0 + s.tol_pct / 100.0)),
        g(s.tol_pct)
    );
    let esr_note = if from_figure {
        format!("ESR {esr}Ω と ESL {esl}H は、データシートの「インピーダンスと周波数」の図の、いちばん低い所を両端の容量で読み、間を直線 (対数) でつないだ値です。図はメーカーも「おおよその目安」としています。")
    } else {
        format!("ESR {esr}Ω はデータシートの表の 100 kHz の最大値、ESL {esl}H は表の値です。実物の ESR はふつうこれより小さい値です。")
    };
    let mut ratings = json!({"v_max": r.vdc, "t_max": s.temp[1], "rows": rows});
    if r.i_rms > 0.0 {
        ratings["ripple"] = json!({"i_rms": r.i_rms, "freq_hz": 100e3});
    }
    let part = json!({
        "name": name,
        "category": "コンデンサ",
        "description": desc,
        "datasheet": s.datasheet,
        "prefix": "C",
        "value": value,
        "pins": [{"number": "1", "name": "1", "side": "left"}, {"number": "2", "name": "2", "side": "right"}],
        "package": {"type": "explicit", "pads": [hole("1", -r.pitch / 2.0, "rect"), hole("2", r.pitch / 2.0, "circle")], "holes": []},
        "footprint_name": format!("C_Rect_L{}_W{}_P{}", g(r.l), g(r.t), g(r.pitch)),
        "height": r.h,
        "body": {"shape": "rect", "w": r.l, "h": r.t, "x": 0.0, "y": 0.0},
        "sim": {
            "kind": "subckt",
            "element": "",
            "name": name,
            "text": model,
            "pins": ["1", "2"],
            "params": {},
            "limits": [
                esr_note,
                format!("損失は 1 つの抵抗で表すので、低い周波数の損失 (tanδ {}) は実物より小さく出ます。漏れ電流は入れていません (絶縁抵抗は数 GΩ 以上)。", s.tan_d),
                format!("容量の許容差 (±{} %) は、ばらつき・最悪ケースの解析でだけ入ります。温度による容量の変化は入れていません ({})。電圧では変わりません。", g(s.tol_pct), s.temp_note),
                "電圧・交流電圧・dV/dt の定格を越えても、シミュレーションでは壊れません。直流の定格電圧は「部品の定格」で点検します。交流の電圧と dV/dt は自分で確かめてください。",
            ],
            "origin": {"kind": "equivalent", "source": s.source}
        },
        "ratings": ratings,
        "glyph": "capacitor"
    });
    serde_json::from_value(part).map_err(|e| format!("{}: {e}", r.part))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every row makes a part whose number says its capacitance, voltage and lead spacing, in a box longer than the spacing.
    #[test]
    fn every_row_agrees_with_its_part_number() {
        let mut n = 0;
        for s in bundled() {
            for r in s.rows() {
                make(s, &r).unwrap();
                n += 1;
                let b = r.part.as_bytes();
                let digit = |k: usize| f64::from(b[k] - b'0');
                if !s.class.is_empty() {
                    // MKX2AW 3 100 4: the decade (3 → 0.1 µF), three figures, the lead spacing
                    let pitch = match b[10] { b'2' => 7.5, b'3' => 10.0, b'4' => 15.0, b'5' => 22.5, b'6' => 27.5, b'7' => 37.5, _ => 0.0 };
                    let cap = (digit(7) + digit(8) / 10.0 + digit(9) / 100.0) * 10f64.powf(digit(6) - 4.0);
                    assert!(r.pitch == pitch && (r.cap_uf / cap - 1.0).abs() < 0.001, "{}", r.part);
                    assert!(r.l > r.pitch && r.h > 7.0 && (3e-9..30e-9).contains(&r.esl), "{}", r.part);
                    continue;
                }
                let (volts, cap) = if s.series == "MKS2" {
                    // MKS2 C 0 3 1001: the decade (3 → 0.1 µF) and four figures ("1001" is 1.0, "4701" 4.7)
                    let v = match b[4] { b'C' => 63.0, b'D' => 100.0, b'F' => 250.0, b'G' => 400.0, b'J' => 630.0, _ => 0.0 };
                    (v, (digit(7) + digit(8) / 10.0) * 10f64.powf(digit(6) - 4.0))
                } else {
                    // R76 I D 1680: the zeros after the three figures, in pF
                    let v = match b[3] { b'I' => 250.0, b'M' => 400.0, b'P' => 630.0, b'Q' => 1000.0, b'T' => 1600.0, b'U' => 2000.0, _ => 0.0 };
                    let pitch = match b[4] { b'D' => 7.5, b'F' => 10.0, b'I' => 15.0, b'N' => 22.5, b'R' => 27.5, b'W' => 37.5, _ => 0.0 };
                    assert_eq!(r.pitch, pitch, "{}", r.part);
                    (v, (digit(6) * 100.0 + digit(7) * 10.0 + digit(8)) * 10f64.powf(digit(5)) * 1e-6)
                };
                assert_eq!(r.vdc, volts, "{}", r.part);
                assert!((r.cap_uf / cap - 1.0).abs() < 0.001, "{}: {} against {cap}", r.part, r.cap_uf);
                assert!(r.l > r.pitch && r.vac < r.vdc && r.t > 2.0, "{}", r.part);
            }
            assert!(s.rows.iter().any(|r| r.0 == s.default), "{}", s.series);
        }
        assert_eq!(n, 65 + 602 + 101 + 55);
    }

    /// The MKS 2's figure at its two ends: 0.01 µF is lowest at 19.8 MHz with 0.19 Ohm, 4.7 µF at 0.71 MHz with 8.9 mOhm.
    #[test]
    fn the_impedance_figure_gives_the_parasitics() {
        let s = &bundled()[0];
        let (r, l) = s.at_resonance(0.01).unwrap();
        assert!((r - 0.191).abs() < 1e-6 && (l * 1e9 - 6.46).abs() < 0.05, "{r} {l}");
        let (r, l) = s.at_resonance(4.7).unwrap();
        assert!((r - 0.0089).abs() < 1e-6 && (l * 1e9 - 10.7).abs() < 0.1, "{r} {l}");
        let (r, _) = s.at_resonance(0.1).unwrap();
        assert!((0.05..0.07).contains(&r), "{r}");
    }

    /// A part carries its table's numbers: the R76's ESR, ESL and rms current; the film is not taken for an electrolytic.
    #[test]
    fn a_part_is_its_rows_values() {
        let p = bundled_parts().iter().find(|p| p.name == "R76ID1680SE30J").unwrap();
        let sim = p.sim.as_ref().unwrap();
        assert!(sim.text.contains("Lesl 1 n_l 8n\nResr n_l n_c 94m\nC1 n_c 2 6.8n"), "{}", sim.text);
        assert_eq!(p.ratings.as_ref().unwrap().ripple.as_ref().unwrap().i_rms, 0.8);
        assert_eq!(p.capacitor_family(), Some("フィルム"));
        let fp = p.footprint().unwrap();
        assert!((fp.pads[1].pos.x - fp.pads[0].pos.x - 7.5).abs() < 1e-9);
    }
}
