//! Reset ICs (voltage supervisors) with three pins: the MAX809 series of onsemi. The output is low while the supply is below the
//! threshold and for a while after it has come back, so a microcontroller starts on a good supply. Few rows, so the table is here; the
//! parts are made when the library is read, one row of the parts list with a drum by the threshold (`drumfam.rs`).
//!
//! The model: a capacitor charged by a constant current while VCC is above the threshold and emptied when it is not (a dip starts the
//! time again); the output follows it, pushed and pulled through the table's output resistances.

use crate::PartDef;
use crate::drumfam::{Family, Member};
use crate::fit::num::g;
use serde_json::json;

/// The letter of the part number, the threshold min, typ and max at 25 °C (V), the supply it watches, and whether onsemi still makes
/// it (June 2024).
type Row = (&'static str, [f64; 3], &'static str, bool);

const ROWS: &[Row] = &[
    ("R", [2.59, 2.63, 2.66], "3.0 V", false),
    ("S", [2.89, 2.93, 2.96], "3.3 V (−10 %)", true),
    ("T", [3.04, 3.08, 3.11], "3.3 V (−5 %)", false),
    ("J", [3.94, 4.00, 4.06], "5 V (−20 %)", false),
    ("M", [4.31, 4.38, 4.45], "5 V (−10 %)", false),
    ("L", [4.56, 4.63, 4.70], "5 V (−5 %)", false),
];

/// The time the output stays low after the supply is good: the table's min and max (s), and the model's (their geometric mean: the
/// table has no typ).
const TIMEOUT: [f64; 3] = [0.14, 0.25, 0.46];
const SHEET: &str = "https://www.onsemi.com/pdf/datasheet/max809s-d.pdf";
const SOURCE: &str = "onsemi MAX809/MAX810 シリーズ データシート (MAX809S/D Rev. 30, 2024-06)";

pub fn bundled_parts() -> &'static [PartDef] {
    static PARTS: std::sync::OnceLock<Vec<PartDef>> = std::sync::OnceLock::new();
    PARTS.get_or_init(|| ROWS.iter().filter_map(|r| make(r).ok()).collect())
}

pub fn families() -> Vec<Family> {
    vec![Family {
        maker: "onsemi".into(),
        series: "MAX809".into(),
        kind: "リセット IC (電源の監視)".into(),
        size: "SOT-23".into(),
        default: "MAX809S".into(),
        members: ROWS.iter().map(|(c, v, supply, _)| Member { name: format!("MAX809{c}"), key: v[1], label: format!("{} V ({supply} 用)", g(v[1], 3)) }).collect(),
        drum: "リセットの電圧 (見張る電源)",
        drum_tip: "電源がこの電圧より下がると、出力が Low になってマイコンを止めます。電源の電圧の許す下限より少し低く、マイコンが動く電圧の下限より高いものを選びます。ホイール・上下のドラッグ・上下の行のクリックで回します",
        range: "しきい値 (2.63〜4.63 V)".into(),
        search: "リセット IC 電圧検出 電源監視 スーパーバイザ supervisor reset brownout MAX809 MCP809 APX809",
    }]
}

/// The output's resistance pulling down and up (Ω): the table's largest drops at its test currents.
fn output(vth: f64) -> (f64, f64) {
    let sink = if vth > 4.05 { 3.2e-3 } else { 1.2e-3 };
    (0.3 / sink, 0.2 * (vth + 0.2) / 500e-6)
}

fn text(name: &str, vth: [f64; 3]) -> String {
    let (lo, hi) = output(vth[1]);
    // 1 nF to 1 V in the time-out
    let i = 1e-9 / TIMEOUT[1];
    [
        format!(".subckt {name} gnd reset vcc"),
        "* the supply current (0.5 uA at 3.3 V)".into(),
        "Bq vcc gnd I=0.15u*max(V(vcc,gnd),0)".into(),
        "* the threshold's difference from part to part (0 V; only the variation analyses move it)".into(),
        "Vtol vt gnd DC 0".into(),
        format!("* spread Vtol {} {} vth (data sheet: {} to {} V at 25 C)", g(vth[0] - vth[1], 4), g(vth[2] - vth[1], 4), g(vth[0], 4), g(vth[2], 4)),
        format!("Bok ok gnd V=step(V(vcc,gnd)-V(vt,gnd)-{},0.005)", g(vth[1], 4)),
        format!("* the time-out: 1 nF charged to 1 V in {} ms while VCC is good, emptied (about 10 us to act) when it is not", g(TIMEOUT[1] * 1e3, 3)),
        "Ct t gnd 1n".into(),
        format!("Bt gnd t I=V(ok,gnd)*{}*(1-step(V(t,gnd)-1.2,0.05))-(1-V(ok,gnd))*18u*V(t,gnd)", g(i, 4)),
        format!("* the output, push-pull: {} ohm down, {} ohm up; it is good from 1 V of VCC", g(lo, 3), g(hi, 3)),
        "Bh h gnd V=step(V(t,gnd)-1,0.02)*V(ok,gnd)".into(),
        format!("Bo reset gnd I=step(V(vcc,gnd)-0.8,0.2)*(V(h,gnd)*(V(reset,gnd)-V(vcc,gnd))/{}+(1-V(h,gnd))*V(reset,gnd)/{})", g(hi, 4), g(lo, 4)),
        "Rl reset gnd 1G".into(),
        format!(".ends {name}"),
    ]
    .join("\n")
}

fn make((code, vth, supply, made): &Row) -> Result<PartDef, String> {
    let name = format!("MAX809{code}");
    let (lo, hi) = output(vth[1]);
    let still = if *made { "MAX809STRG は生産中 (2024-06)" } else { "onsemi の品は生産終了 (2024-06)。同じ型番・同じピンの品がほかのメーカーから出ているので、買う品のデータシートでしきい値を確かめる" };
    let v = json!({
        "name": name,
        "category": "電源管理",
        "description": format!(
            "リセット IC {name} (SOT-23、ピン1=GND 2=RESET 3=VCC)。{supply} の電源を見張り、{} V より下がると RESET を Low にしてマイコンを止め、電源が戻ってから約 0.25 秒 (0.14〜0.46 秒) たつと High に戻す。電源を入れたとき・電圧が落ちたときの誤動作を防ぐ。外付けの部品は要らず、RESET (Low で効く、プッシュプル) をマイコンのリセットの足へつなぐだけ。{still}。データシート (onsemi) の表から作った等価モデル",
            g(vth[1], 3)
        ),
        "datasheet": SHEET,
        "prefix": "U",
        "value": name,
        "pins": [{"number": "3", "name": "VCC", "side": "top"}, {"number": "2", "name": "RESET", "side": "right", "kind": "output"}, {"number": "1", "name": "GND", "side": "bottom"}],
        "package": {"type": "explicit", "pads": [
            {"pin": "1", "x": -0.95, "y": -0.95, "shape": "rect", "w": 0.9, "h": 0.8},
            {"pin": "2", "x": 0.95, "y": -0.95, "shape": "rect", "w": 0.9, "h": 0.8},
            {"pin": "3", "x": 0.0, "y": 0.95, "shape": "rect", "w": 0.9, "h": 0.8}
        ]},
        "footprint_name": "SOT-23",
        "sim": {
            "kind": "subckt",
            "name": name,
            "text": text(&name, *vth),
            "pins": ["1", "2", "3"],
            "limits": [
                format!("データシートの表から作った等価モデルです (メーカーのモデルではありません)。しきい値 {} V (25 ℃ の typ)、電源電流 0.5 µA (3.3 V)、出力の抵抗は表の最大の電圧から Low {} Ω・High {} Ω。", g(vth[1], 3), g(lo, 3), g(hi, 3)),
                "リセットの時間は表に最小 140 ms と最大 460 ms しか無いので、間の 250 ms にしました。実物はこの間のどこかです。途中で電源がまた下がると、時間は初めから数え直します。".to_string(),
                format!("しきい値の個体差 ({}〜{} V) は、ばらつき・最悪ケースの解析でだけ入ります。", g(vth[0], 3), g(vth[2], 3)),
                "動作点から始める解析では、電源がずっと入っていたものとして RESET は High です。電源を入れた瞬間を見るには、電源を PULSE か PWL で 0 V から上げます。".to_string(),
                "扱わないもの: しきい値の温度による変化 (30 ppm/℃)、VCC が 1 V より低いときの出力、µs の短い落ち込みを無視する特性の細かい形。".to_string(),
            ],
            "origin": {"kind": "equivalent", "source": SOURCE},
        },
        "ratings": {
            "v_max": 6.0,
            "t_max": 125.0,
            "theta_ja": 301.0,
            "rows": [
                {"name": "しきい値 VTH", "value": format!("{} V ({}〜{} V)", g(vth[1], 3), g(vth[0], 3), g(vth[2], 3)), "condition": "VCC が下がるとき、25 ℃"},
                {"name": "リセットの時間", "value": "140〜460 ms", "condition": "VCC が戻ってから RESET が High になるまで"},
                {"name": "落ちてから RESET まで", "value": "10 µs (代表)", "condition": "100 mV 下がったとき"},
                {"name": "電源電圧", "value": "1.0〜5.5 V", "condition": "0〜70 ℃"},
                {"name": "電源電流", "value": "0.5 µA (代表)、1.2 µA (最大)", "condition": "VCC = 3.3 V"},
                {"name": "出力の電流", "value": "20 mA (絶対最大)", "condition": ""},
            ],
        },
    });
    serde_json::from_value(v).map_err(|e| format!("{name}: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_row_makes_its_part() {
        assert_eq!(bundled_parts().len(), ROWS.len());
        for p in bundled_parts() {
            assert!(!p.has_errors(), "{}: {:?}", p.name, p.validate());
            assert!(p.footprint().unwrap().tight_pads().is_empty(), "{}", p.name);
        }
    }
}
