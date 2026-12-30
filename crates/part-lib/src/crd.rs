//! Current regulating diodes (constant current whatever the voltage) made from the maker's table: `crds/*.crd.json`, one row per
//! part. SEMITEC's E series with leads, 0.1 to 18 mA. The parts are made when the library is read and are not files; the parts
//! list shows the series as one row with a drum by the current (`drumfam.rs`).
//!
//! The model is I = Ip tanh(a V) with the middle of the table's temperature coefficient, a plain diode the other way round. `a`
//! puts 80 % of the current at the voltage read off the figure (the table's Vk only says where 80 % is reached at the latest).
//! The current is a source inside the model, for the table's min and max to take part in the worst-case runs.

use crate::PartDef;
use crate::drumfam::{Family, Member};
use serde::Deserialize;
use serde_json::json;

/// One series: the maker's table and what all its parts share.
#[derive(Clone, Debug, Deserialize)]
pub struct Series {
    pub maker: String,
    pub series: String,
    /// The rated power (W, up to 60 °C) and the thermal resistance to the air (°C/W).
    pub power_w: f64,
    pub theta_ja: f64,
    pub tj: f64,
    pub temp: [f64; 2],
    /// The highest current the wrong way round (mA).
    pub reverse_ma: f64,
    pub datasheet: String,
    pub source: String,
    pub checked: String,
    pub default: String,
    pub rows: Vec<TableRow>,
}

/// A row as the file holds it: the part number, then the pinch-off current typ, min and max (mA, at 10 V), the knee voltage Vk (at
/// least 80 % of the current there), the highest voltage, the temperature coefficient's two ends (%/°C), the voltage where the
/// figure's curve reaches 80 % (V); and the mark printed on the body.
pub type TableRow = (String, [f64; 8], String);

const BUNDLED: &[&str] = &[include_str!("../crds/E.crd.json")];

/// The bundled series (`crates/part-lib/crds/`).
pub fn bundled() -> &'static [Series] {
    static ALL: std::sync::OnceLock<Vec<Series>> = std::sync::OnceLock::new();
    ALL.get_or_init(|| BUNDLED.iter().filter_map(|t| serde_json::from_str(t).ok()).collect())
}

/// Every part of the bundled series (made once).
pub fn bundled_parts() -> &'static [PartDef] {
    static PARTS: std::sync::OnceLock<Vec<PartDef>> = std::sync::OnceLock::new();
    PARTS.get_or_init(|| bundled().iter().flat_map(|s| s.rows.iter().filter_map(move |r| make(s, r).ok())).collect())
}

/// The bundled series as families of the parts list.
pub fn families() -> Vec<Family> {
    bundled()
        .iter()
        .map(|s| {
            let members: Vec<Member> = s.rows.iter().map(|(part, x, _)| Member { name: part.clone(), key: x[0], label: format!("{} mA (最大 {} V)", g(x[0]), g(x[4])) }).collect();
            let range = format!("流す電流 ({}〜{} mA)", g(members.first().map_or(0.0, |m| m.key)), g(members.last().map_or(0.0, |m| m.key)));
            Family {
                maker: s.maker.clone(),
                series: s.series.clone(),
                kind: "定電流ダイオード (CRD)".into(),
                size: "足つき (DO-35 と同じ大きさ)".into(),
                default: s.default.clone(),
                members,
                drum: "電流 (最大の電圧)",
                drum_tip: "電圧が変わっても一定に保たれる電流の標準値と、かっこ内はかけてよい最大の電圧。普通の LED には 5〜15 mA。足りなければ同じ向きに並列にすると、電流が足し算になります。ホイール・上下のドラッグ・上下の行のクリックで回します",
                range,
                search: "定電流ダイオード CRD 電流制限 LED 一定の電流",
            }
        })
        .collect()
}

fn g(x: f64) -> String {
    let s = format!("{x:.4}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// `a` of I = Ip tanh(a V): 80 % of the current at `v80`.
pub fn knee(v80: f64) -> f64 {
    0.8f64.atanh() / v80
}

/// The part of a row.
pub fn make(s: &Series, row: &TableRow) -> Result<PartDef, String> {
    let (name, x, mark) = row;
    let [ip, lo, hi, vk, vmax, t0, t1, v80] = *x;
    if !(lo > 0.0 && lo < ip && ip < hi && v80 > 0.0 && v80 <= vk && vk < vmax && t0 < t1) {
        return Err(format!("{name}: 最小 < 標準 < 最大、肩の電圧 < 最大の電圧 の順になっていません"));
    }
    let sub = name.replace('-', "_");
    let tc = 0.5 * (t0 + t1);
    let text = [
        format!(".subckt {sub} a k"),
        format!("* {} mA at 10 V, 80 % of it at {} V (figure), {} %/C", g(ip), g(v80), g(tc)),
        // 1 V = 1 mA
        format!("Vip ip k DC {}", g(ip)),
        format!("* spread Vip {} {} ピンチオフ電流 (data sheet: min 〜 max)", g(lo), g(hi)),
        format!("Bi a k I=1m*V(ip,k)*tanh({}*max(V(a,k),0))*(1+({})*(temp-25))", crate::fit::num::g(knee(v80), 4), crate::fit::num::g(tc / 100.0, 4)),
        "* the other way round it is a plain diode".into(),
        "Drev k a DREV".into(),
        ".model DREV D(IS=1e-12 N=1.2 RS=1)".into(),
        format!(".ends {sub}"),
    ]
    .join("\n");
    let pad = |pin: &str, x: f64, shape: &str| json!({"pin": pin, "x": x, "y": 0.0, "shape": shape, "w": 1.8, "h": 1.8, "drill": 0.9});
    // the voltage where the rated power is reached, with the current it holds
    let hot = s.power_w / (ip * 1e-3);
    let heat = if hot < vmax { format!("発熱は 電圧 × 電流 で、{} V を越えると定格の {} mW を越えます。", g(hot.floor()), g(s.power_w * 1e3)) } else { String::new() };
    let signed = |v: f64| format!("{}{}", if v > 0.0 { "+" } else { "" }, g(v)).replace('-', "−");
    let description = format!(
        "{} {name} 定電流ダイオード (CRD、足つき)。アノードからカソードへ、電圧が {} V より高ければ電圧によらず約 {} mA ({}〜{} mA) を流す。電源と LED に直列に入れるだけで、電源の電圧が変わっても LED の明るさが変わらない。最大 {} V。{heat}帯のある側がカソードで、逆向きでは電流を止めない (普通のダイオードのように流れる)。本体の印は {mark}。データシート ({}) の表と図から作った等価モデル ({})",
        s.maker, g(vk), g(ip), g(lo), g(hi), g(vmax), s.source, s.checked
    );
    let v = json!({
        "name": name,
        "category": "定電流ダイオード",
        "description": description,
        "datasheet": s.datasheet,
        "prefix": "D",
        "value": name,
        "glyph": "diode",
        "pins": [{"number": "A", "name": "A", "side": "left"}, {"number": "K", "name": "K", "side": "right"}],
        "package": {"type": "explicit", "pads": [pad("K", -3.81, "rect"), pad("A", 3.81, "circle")], "holes": []},
        "footprint_name": "D_DO-35_P7.62",
        "sim": {
            "kind": "subckt",
            "name": sub,
            "text": text,
            "pins": ["A", "K"],
            "limits": [
                format!("電流 I = {} mA × tanh({} × V)。標準のピンチオフ電流 (10 V) と、代表特性の図で電流が 80 % になる電圧 {} V を通します (表の肩の電圧 {} V は、80 % になる電圧の最大です)。肩より上は電圧によらず一定です (表の比の最大は 1.1)。", g(ip), g(knee(v80)), g(v80), g(vk)),
                format!("電流の個体差 ({}〜{} mA) は、ばらつき・最悪ケースの解析でだけ入ります。温度係数は表の範囲 ({}〜{} %/°C) の真ん中 {} %/°C です。発熱で電流が変わる様子は、自己発熱の解析で見られます。", g(lo), g(hi), signed(t0), signed(t1), signed(tc)),
                "逆向きのダイオードの電圧は、データシートに数値が無いので普通のシリコンのダイオードの値です。容量、最大の電圧を越えたときの降伏は入っていません。",
            ],
            "origin": {"kind": "equivalent", "source": format!("{} ({name} の行)", s.source)},
        },
        "ratings": {
            "v_max": vmax,
            "p_max": s.power_w,
            "t_max": s.tj,
            "theta_ja": s.theta_ja,
            "rows": [
                {"name": "ピンチオフ電流", "value": format!("{} mA ({}〜{} mA)", g(ip), g(lo), g(hi)), "condition": "10 V、25 ℃"},
                {"name": "肩の電圧 Vk", "value": format!("{} V", g(vk)), "condition": "電流が標準の 80 % 以上になる電圧"},
                {"name": "最大の電圧", "value": format!("{} V", g(vmax)), "condition": ""},
                {"name": "定格電力", "value": format!("{} mW", g(s.power_w * 1e3)), "condition": "60 ℃ まで。150 ℃ で 0"},
                {"name": "逆向きの電流", "value": format!("{} mA (最大)", g(s.reverse_ma)), "condition": ""},
                {"name": "温度係数", "value": format!("{}〜{} %/℃", signed(t0), signed(t1)), "condition": ""},
                {"name": "使える温度", "value": format!("{}〜{} ℃", g(s.temp[0]).replace('-', "−"), g(s.temp[1])), "condition": ""},
            ],
        },
    });
    serde_json::from_value(v).map_err(|e| format!("{name}: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every row makes a valid part, and its number says its current (E-102: 10 x 10^2 uA).
    #[test]
    fn every_row_makes_its_part() {
        for s in bundled() {
            assert_eq!(s.rows.len(), 16);
            for row in &s.rows {
                let p = make(s, row).unwrap();
                assert!(!p.validate().iter().any(|i| i.error), "{}: {:?}", row.0, p.validate());
                let k: Vec<f64> = row.0[2..].bytes().map(|b| f64::from(b - b'0')).collect();
                let ma = (k[0] * 10.0 + k[1]) * 10f64.powf(k[2]) / 1e3;
                assert!((row.1[0] - ma).abs() < 1e-9, "{}: {} mA, not {ma}", row.0, row.1[0]);
            }
            assert!(s.rows.iter().any(|r| r.0 == s.default));
        }
    }
}
