//! Electric double-layer capacitors with leads (KEMET FT, 5.5 V): the data sheet's seven parts, shown in the parts list as one
//! row with a drum of the capacitances (`drumfam.rs`). The model is the nominal capacitance and the highest ESR of the table.

use crate::PartDef;
use crate::drumfam::{Family, Member};
use serde_json::json;

const DATASHEET: &str = "https://content.kemet.com/datasheets/KEM_S6014_FT.pdf";
const SOURCE: &str = "KEMET FT Series データシート (S6014_FT、2026-02-13)";

/// Part number, capacitance by charging and by discharging (F), highest ESR at 1 kHz (Ohm), highest current after 30 minutes (mA),
/// diameter, height, lead spacing, and the flat lead's thickness and width (mm).
type Row = (&'static str, f64, f64, f64, f64, f64, f64, f64, f64, f64);
const ROWS: &[Row] = &[
    ("FT0H104ZF", 0.10, 0.14, 16.0, 0.15, 11.5, 8.5, 5.08, 0.4, 1.2),
    ("FT0H224ZF", 0.22, 0.28, 10.0, 0.33, 14.5, 12.0, 5.08, 0.4, 1.2),
    ("FT0H474ZF", 0.47, 0.60, 6.5, 0.71, 16.5, 13.0, 5.08, 0.4, 1.2),
    ("FT0H105ZF", 1.0, 1.3, 3.5, 1.5, 21.5, 13.0, 7.62, 0.6, 1.2),
    ("FT0H225ZF", 2.2, 2.8, 1.8, 3.3, 28.5, 14.0, 10.16, 0.6, 1.4),
    ("FT0H335ZF", 3.3, 4.2, 1.0, 5.0, 36.5, 15.0, 15.0, 0.6, 1.7),
    ("FT0H565ZF", 5.6, 7.2, 0.6, 8.4, 44.5, 17.0, 20.0, 1.0, 1.4),
];

fn g(x: f64) -> String {
    crate::fit::num::g(x, 4)
}

/// Every part (made once).
pub fn bundled_parts() -> &'static [PartDef] {
    static PARTS: std::sync::OnceLock<Vec<PartDef>> = std::sync::OnceLock::new();
    PARTS.get_or_init(|| ROWS.iter().filter_map(|r| make(r).ok()).collect())
}

pub fn families() -> Vec<Family> {
    vec![Family {
        maker: "KEMET".into(),
        series: "FT0H".into(),
        kind: "電気二重層コンデンサ (スーパーキャパシタ) 5.5 V".into(),
        size: "足つき".into(),
        default: "FT0H105ZF".into(),
        members: ROWS.iter().map(|r| Member { name: r.0.into(), key: r.1, label: format!("{} F (ESR {} Ω)", g(r.1), g(r.3)) }).collect(),
        drum: "容量 (内部抵抗)",
        drum_tip: "容量が大きいほど、停電のときに長くもちます。もつ時間の目安は 容量 × 下がってよい電圧 ÷ 電流 (1 F で 5 V から 3 V まで、1 mA なら約 2000 秒)。かっこは内部抵抗の最大で、流す電流 × これだけ電圧がすぐ下がります。ホイール・上下のドラッグ・上下の行のクリックで回します",
        range: "容量 (0.1〜5.6 F)".into(),
        search: "電気二重層 コンデンサ スーパーキャパシタ EDLC バックアップ 時計 メモリ 停電",
    }]
}

fn make(r: &Row) -> Result<PartDef, String> {
    let &(name, c, c_dis, esr, ma, d, h, pitch, t, w) = r;
    // a round hole for the flat lead: its diagonal and the usual clearance
    let up = |v: f64| ((v * 10.0 - 1e-9).ceil()) / 10.0;
    let drill = up((t * t + w * w).sqrt() + crate::thru_hole::HOLE_CLEARANCE);
    let pad = up(drill + 2.0 * crate::thru_hole::ANNULAR_RING);
    let hole = |pin: &str, x: f64, shape: &str| json!({"pin": pin, "x": x, "y": 0.0, "shape": shape, "w": pad, "h": pad, "drill": drill, "slot": 0.0, "slot_v": false});
    let v = json!({
        "name": name,
        "category": "コンデンサ",
        "description": format!("KEMET {name} 電気二重層コンデンサ (スーパーキャパシタ) {} F −20 %/+80 % 5.5 V。φ{} × {} mm、足の間隔 {} mm。停電のとき時計やメモリの電気をもたせる用途に。極性があり、1 番ピン (四角いパッド) が +、本体に帯のある側が −。内部抵抗が最大 {} Ω と大きいので、電源の平滑 (リップルの吸収) や大きい電流には使えません。電源を入れた直後は空なので大きい電流が流れます: 抵抗を直列に入れてください。穴径 {} mm は平たい足 ({} × {} mm) が入る丸穴の目安。{SOURCE} で確かめた (2026-12-30)", g(c), g(d), g(h), g(pitch), g(esr), g(drill), g(t), g(w)),
        "datasheet": DATASHEET,
        "prefix": "C",
        "value": g(c),
        "pins": [{"number": "1", "name": "1", "side": "left"}, {"number": "2", "name": "2", "side": "right"}],
        "package": {"type": "explicit", "pads": [hole("1", -pitch / 2.0, "rect"), hole("2", pitch / 2.0, "circle")], "holes": []},
        "footprint_name": format!("CP_EDLC_D{}_P{}", g(d), g(pitch)),
        "height": h,
        "body": {"shape": "circle", "w": d, "h": 0.0, "x": 0.0, "y": 0.0, "mark": "plus", "mark_pin": "1"},
        "sim": {
            "kind": "subckt",
            "element": "",
            "name": name,
            "text": format!(".subckt {name} 1 2\nResr 1 n_c {}\nC1 n_c 2 {}\n* spread C1 {} {} 容量 (data sheet: -20/+80 %)\n.ends", g(esr), g(c), g(c * 0.8), g(c * 1.8)),
            "pins": ["1", "2"],
            "limits": [
                format!("容量は公称の {} F (充電して測る方法)。放電して測ると {} F です。ESR は表の 1 kHz の最大 {} Ω を、全部の周波数で一定にしています。", g(c), g(c_dis), g(esr)),
                format!("自己放電と、充電のあとも長く流れ続ける電流 (表では 30 分後に最大 {} mA) は入っていません。何日ももたせる計算では、実物のほうが早く電圧が下がります。", g(ma)),
                "容量の許容差 (−20 %/+80 %) は、ばらつき・最悪ケースの解析でだけ入ります。−25 ℃では容量が最悪で半分、−40 ℃では 3 割まで減ることがありますが、温度による変化は入っていません。",
                "1 F ほどの充電は数十秒かかります。過渡解析は時間を長く (秒の単位に) してください。",
            ],
            "origin": {"kind": "equivalent", "source": SOURCE},
        },
        "ratings": {
            "v_max": 5.5,
            "t_max": 85.0,
            "rows": [
                {"name": "使える電圧", "value": "5.5 V (最大)", "condition": "85 ℃まで"},
                {"name": "容量", "value": format!("{} F (充電)・{} F (放電)", g(c), g(c_dis)), "condition": "−20 %/+80 %"},
                {"name": "ESR", "value": format!("{} Ω (最大)", g(esr)), "condition": "1 kHz、10 mA"},
                {"name": "充電を続けたときの電流", "value": format!("{} mA (最大)", g(ma)), "condition": "30 分後"},
                {"name": "使える温度", "value": "−40〜85 ℃", "condition": ""},
            ],
        },
        "glyph": "electrolytic",
    });
    serde_json::from_value(v).map_err(|e| format!("{name}: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_row_is_a_part_whose_number_says_its_capacitance() {
        assert_eq!(bundled_parts().len(), ROWS.len());
        for (p, r) in bundled_parts().iter().zip(ROWS) {
            assert!(!p.has_errors(), "{}: {:?}", p.name, p.validate());
            assert!(p.footprint().unwrap().tight_pads().is_empty(), "{}", p.name);
            // 105: 10 and five zeros, in µF
            let k: Vec<u32> = p.name[4..7].bytes().map(|b| u32::from(b - b'0')).collect();
            assert!((f64::from(k[0] * 10 + k[1]) * 10f64.powi(k[2] as i32) * 1e-6 / r.1 - 1.0).abs() < 1e-9, "{}", p.name);
            // the maker's rule: the current after 30 minutes is at most 1.5 CV mA per ... the table keeps one ratio to C
            assert!((1.4..1.6).contains(&(r.4 / r.1)), "{}", p.name);
        }
    }
}
