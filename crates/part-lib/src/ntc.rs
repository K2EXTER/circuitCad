//! NTC thermistors made from a maker's table: `ntcs/*.ntc.json`, one file per series, its rows by the size of the chip. The parts are
//! made when the library is read and are not files; the parts list shows each size as one row with a drum by the resistance at 25 °C
//! (`drumfam.rs`).
//!
//! A table that gives B for several ranges (25/50, 25/85, 25/100) says how B grows with the temperature: the model's exponent is
//! B0 x + C x² with x = 1/T − 1/298.15 K, through those B in the least squares, so it holds over more of the range than one B does.

use crate::PartDef;
use crate::drumfam::{Family, Member};
use serde::Deserialize;
use serde_json::json;

#[derive(Clone, Debug, Deserialize)]
pub struct Series {
    pub maker: String,
    pub series: String,
    pub temp: [f64; 2],
    /// The upper temperature of each B of the rows (°C; the lower is 25).
    pub b_to: Vec<f64>,
    pub datasheet: String,
    pub source: String,
    pub checked: String,
    pub sizes: Vec<Size>,
}

/// The parts of one size.
#[derive(Clone, Debug, Deserialize)]
pub struct Size {
    /// The family's name in the parts list ("NTCG10"), and the size in words ("0402 (1005)").
    pub series: String,
    pub size: String,
    /// The body (mm): length, width, height.
    pub body: [f64; 3],
    /// The lands (mm): centre from the middle, width along the part, height across.
    pub pad: [f64; 3],
    pub footprint: String,
    /// The rated power at 25 °C (W) and the dissipation factor (mW/K).
    pub power_w: f64,
    pub dissipation: f64,
    pub default: String,
    pub rows: Vec<TableRow>,
}

/// The part number, the resistance at 25 °C (Ω) and its tolerance (%), the B constants of `b_to` (K) and their tolerance (%), and the
/// highest current it may carry (mA).
pub type TableRow = (String, f64, f64, Vec<f64>, f64, f64);

const BUNDLED: &[&str] = &[include_str!("../ntcs/NTCG.ntc.json")];

/// The bundled series (`crates/part-lib/ntcs/`).
pub fn bundled() -> &'static [Series] {
    static ALL: std::sync::OnceLock<Vec<Series>> = std::sync::OnceLock::new();
    ALL.get_or_init(|| BUNDLED.iter().filter_map(|t| serde_json::from_str(t).ok()).collect())
}

/// Every part of the bundled series (made once).
pub fn bundled_parts() -> &'static [PartDef] {
    static PARTS: std::sync::OnceLock<Vec<PartDef>> = std::sync::OnceLock::new();
    PARTS.get_or_init(|| bundled().iter().flat_map(|s| s.sizes.iter().flat_map(move |z| z.rows.iter().filter_map(move |r| make(s, z, r).ok()))).collect())
}

/// The bundled sizes as families of the parts list.
pub fn families() -> Vec<Family> {
    bundled()
        .iter()
        .flat_map(|s| {
            s.sizes.iter().map(move |z| {
                let members: Vec<Member> = z.rows.iter().map(|r| Member { name: r.0.clone(), key: r.1, label: format!("{} (B {} K、±{} %)", ohms(r.1), g(main_b(s, r)), g(r.2)) }).collect();
                Family {
                    maker: s.maker.clone(),
                    series: z.series.clone(),
                    kind: "NTC サーミスタ".into(),
                    size: z.size.clone(),
                    default: z.default.clone(),
                    range: format!("25 ℃ の抵抗 ({}〜{})", ohms(members[0].key), ohms(members[members.len() - 1].key)),
                    members,
                    drum: "25 ℃ の抵抗 (B 定数)",
                    drum_tip: "25 ℃ での抵抗と、かっこ内は温度で下がる速さ (B 定数、大きいほど急) と抵抗の許容差。温度を測るには 10 kΩ・B 3435 K が定番で、同じくらいの抵抗と組んで分圧します。ホイール・上下のドラッグ・上下の行のクリックで回します",
                    search: "NTC サーミスタ 温度センサ thermistor 10k B3435 B3950",
                }
            })
        })
        .collect()
}

fn g(x: f64) -> String {
    let s = format!("{x:.4}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// "47 kΩ".
fn ohms(r: f64) -> String {
    if r >= 1e6 {
        format!("{} MΩ", g(r / 1e6))
    } else if r >= 1e3 {
        format!("{} kΩ", g(r / 1e3))
    } else {
        format!("{} Ω", g(r))
    }
}

/// The B the part is known by: 25/85 where the table has it.
fn main_b(s: &Series, r: &TableRow) -> f64 {
    let k = s.b_to.iter().position(|t| *t == 85.0).unwrap_or(0);
    r.3[k]
}

/// B0 and C of ln(R / R25) = B0 x + C x², x = 1/T − 1/298.15 K: the straight line through the table's B against x.
pub fn law(b_to: &[f64], b: &[f64]) -> (f64, f64) {
    let x: Vec<f64> = b_to.iter().map(|t| 1.0 / (t + 273.15) - 1.0 / 298.15).collect();
    let n = x.len() as f64;
    let (mx, mb) = (x.iter().sum::<f64>() / n, b.iter().sum::<f64>() / n);
    let xx: f64 = x.iter().map(|v| (v - mx).powi(2)).sum();
    let c = if xx > 0.0 { x.iter().zip(b).map(|(v, w)| (v - mx) * (w - mb)).sum::<f64>() / xx } else { 0.0 };
    (mb - c * mx, c)
}

/// The part of a row.
pub fn make(s: &Series, z: &Size, row: &TableRow) -> Result<PartDef, String> {
    let (name, r25, tol, b, b_tol, ma) = row;
    if !(*r25 > 0.0 && b.len() == s.b_to.len() && b.iter().all(|b| (1000.0..10000.0).contains(b)) && *tol > 0.0) {
        return Err(format!("{name}: 抵抗と B 定数を確かめてください"));
    }
    let (b0, c) = law(&s.b_to, b);
    let x = "(1/(temp+273.15)-1/298.15)";
    let (b0t, ct) = (crate::fit::num::g(b0, 6), crate::fit::num::g(c, 6));
    let text = [
        format!(".subckt {name} a b"),
        format!("* {} at 25 C; the law's slope {b0t} K there, bent by {ct} K2 through the table's B", ohms(*r25)),
        "Vtol t b DC 0".into(),
        format!("* spread Vtol {} {} 25 ℃ の抵抗の許容差 (data sheet: ±{} %)", g(-tol / 100.0), g(tol / 100.0), g(*tol)),
        format!("Br a b I=V(a,b)/({}*exp({b0t}*{x}+({ct})*{x}*{x})*(1+V(t,b)))", crate::fit::num::g(*r25, 6)),
        format!(".ends {name}"),
    ]
    .join("\n");
    let bs: Vec<String> = s.b_to.iter().zip(b).map(|(t, b)| format!("B25/{} {} K", g(*t), g(*b))).collect();
    let main = main_b(s, row);
    let pad = |pin: &str, side: f64| json!({"pin": pin, "x": side * z.pad[0], "y": 0.0, "shape": "rect", "w": z.pad[1], "h": z.pad[2]});
    let v = json!({
        "name": name,
        "category": "センサ",
        "description": format!(
            "{} {name} NTC サーミスタ {} ±{} % (25 ℃)・B25/85 {} K ±{} % ({} のチップ)。温度が上がると抵抗が下がる。温度を測るときは、同じくらいの抵抗と組んで分圧し、流す電流は {} mA 以下 (自分の熱で温度がずれるので、もっと小さく)。熱放散定数 {} mW/K、使える温度 {}〜+{} ℃。データシート ({}) の表から作った等価モデル ({})",
            s.maker, ohms(*r25), g(*tol), g(main), g(*b_tol), z.size, g(*ma), g(z.dissipation), g(s.temp[0]).replace('-', "−"), g(s.temp[1]), s.source, s.checked
        ),
        "datasheet": s.datasheet,
        "prefix": "RT",
        "value": format!("{} B{}", ohms(*r25).replace([' ', 'Ω'], ""), g(main)),
        "glyph": "resistor",
        "pins": [{"number": "1", "name": "1", "side": "left"}, {"number": "2", "name": "2", "side": "right"}],
        "package": {"type": "explicit", "pads": [pad("1", -1.0), pad("2", 1.0)], "holes": []},
        "footprint_name": z.footprint,
        "height": z.body[2],
        "body": {"shape": "rect", "w": z.body[0], "h": z.body[1]},
        "sim": {
            "kind": "subckt",
            "name": name,
            "text": text,
            "pins": ["1", "2"],
            "limits": [
                "抵抗値はシミュレーションの温度で決まります。温度は解析タブの温度の設定・温度スイープで変わります (回路全体が同じ温度になります)。",
                format!("表の {} を通る曲線です (B が温度で変わる分も入れた式)。25〜{} ℃ の外、とくに低い温度は式を延ばした値で、メーカーの抵抗-温度表とは少しずれます。", bs.join("・"), g(s.b_to.iter().copied().fold(0.0, f64::max))),
                format!("25 ℃ の抵抗の許容差 ±{} % は、ばらつき・最悪ケースの解析でだけ入ります。B 定数の許容差 ±{} % は入っていません。", g(*tol), g(*b_tol)),
                format!("自己発熱 (流す電流で温度が上がる。熱放散定数 {} mW/K) と熱の伝わりの遅れは入っていません。", g(z.dissipation)),
            ],
            "origin": {"kind": "equivalent", "source": format!("{} ({name} の行)", s.source)},
        },
        "ratings": {
            "p_max": z.power_w,
            "i_max": ma * 1e-3,
            "rows": [
                {"name": "抵抗値", "value": format!("{} ±{} %", ohms(*r25), g(*tol)), "condition": "25 ℃"},
                {"name": "B 定数", "value": format!("{} K ±{} %", g(main), g(*b_tol)), "condition": "B25/85"},
                {"name": "ほかの範囲の B", "value": bs.join("・"), "condition": ""},
                {"name": "流してよい電流", "value": format!("{} mA (最大)", g(*ma)), "condition": "25 ℃"},
                {"name": "熱放散定数", "value": format!("{} mW/K", g(z.dissipation)), "condition": ""},
                {"name": "使える温度", "value": format!("{}〜+{} ℃", g(s.temp[0]).replace('-', "−"), g(s.temp[1])), "condition": ""},
            ],
        },
    });
    serde_json::from_value(v).map_err(|e| format!("{name}: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every row makes a valid part; the part number says its resistance (NTCG103JF103FT1: 10 x 10^3 Ω), and the law gives the table's
    /// B back.
    #[test]
    fn every_row_makes_its_part() {
        for s in bundled() {
            for z in &s.sizes {
                assert!(z.rows.windows(2).all(|w| w[0].1 <= w[1].1), "{}: by resistance", z.series);
                for row in &z.rows {
                    let p = make(s, z, row).unwrap();
                    assert!(!p.validate().iter().any(|i| i.error), "{}: {:?}", row.0, p.validate());
                    assert!(p.footprint().unwrap().tight_pads().is_empty(), "{}", row.0);
                    let code: f64 = row.0[9..11].parse::<f64>().unwrap() * 10f64.powi(row.0[11..12].parse().unwrap());
                    assert_eq!(code, row.1, "{}", row.0);
                    let (b0, c) = law(&s.b_to, &row.3);
                    for (t, b) in s.b_to.iter().zip(&row.3) {
                        let x = 1.0 / (t + 273.15) - 1.0 / 298.15;
                        assert!((b0 + c * x - b).abs() < 4.0, "{}: B25/{t} {} for {b}", row.0, b0 + c * x);
                    }
                }
            }
        }
    }
}
