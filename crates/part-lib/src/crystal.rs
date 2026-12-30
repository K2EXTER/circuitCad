//! Quartz crystals and ceramic resonators made from the makers' tables: `crystals/*.xtal.json`, one row per frequency. The parts are
//! made when the library is read and are not files; the parts list shows a series as one row with a drum by the frequency
//! (`drumfam.rs`).
//!
//! The model is the equivalent circuit R1-L1-C1 with C0 across it (`fit::CrystalSpec` for quartz, whose nominal frequency is the one
//! with its load capacitance). A ceramic resonator with three leads has its two load capacitors inside, from each end to the middle
//! lead, and its table gives the series resonance itself.

use crate::PartDef;
use crate::drumfam::{Family, Member};
use crate::fit::{self, num::g};
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Clone, Debug, Deserialize)]
pub struct Series {
    pub maker: String,
    pub series: String,
    /// What it is: "水晶振動子 (足つき)".
    pub kind: String,
    pub size: String,
    pub default: String,
    /// Three leads, the load capacitors inside.
    #[serde(default)]
    pub resonator: bool,
    /// Where R1, C1 and C0 come from, for the model's notes.
    pub constants: String,
    /// The frequency's tolerance and the operating temperature, in words.
    pub tolerance: String,
    pub temp: String,
    /// The highest drive level, in words (none: not in the data sheet).
    #[serde(default)]
    pub drive: String,
    pub note: String,
    pub package: Value,
    pub footprint: String,
    pub height: f64,
    #[serde(default)]
    pub body: Option<Value>,
    pub datasheet: String,
    pub source: String,
    pub checked: String,
    pub rows: Vec<TableRow>,
}

/// The part's name, its value ("16MHz"), then the frequency (MHz; a resonator's series resonance Fr), R1 (Ω), C1 (fF), C0 (pF) and
/// the load capacitance (pF; a resonator's two capacitors inside, each).
pub type TableRow = (String, String, [f64; 5]);

const BUNDLED: &[&str] = &[
    include_str!("../crystals/HC49US.xtal.json"),
    include_str!("../crystals/C-TYPE.xtal.json"),
    include_str!("../crystals/TFSM.xtal.json"),
    include_str!("../crystals/CSTLS.xtal.json"),
];

/// The bundled series (`crates/part-lib/crystals/`).
pub fn bundled() -> &'static [Series] {
    static ALL: std::sync::OnceLock<Vec<Series>> = std::sync::OnceLock::new();
    ALL.get_or_init(|| BUNDLED.iter().filter_map(|t| serde_json::from_str(t).ok()).collect())
}

/// Every part of the bundled series (made once).
pub fn bundled_parts() -> &'static [PartDef] {
    static PARTS: std::sync::OnceLock<Vec<PartDef>> = std::sync::OnceLock::new();
    PARTS.get_or_init(|| bundled().iter().flat_map(|s| s.rows.iter().filter_map(move |r| make(s, r).ok())).collect())
}

/// "11.0592 MHz", "32.768 kHz".
fn hz(mhz: f64) -> String {
    if mhz < 1.0 { format!("{} kHz", g(mhz * 1e3, 6)) } else { format!("{} MHz", g(mhz, 8)) }
}

/// The nominal frequency a value says (MHz).
fn nominal(value: &str) -> Option<f64> {
    match value.strip_suffix("kHz") {
        Some(k) => k.parse::<f64>().ok().map(|k| k * 1e-3),
        None => value.strip_suffix("MHz")?.parse().ok(),
    }
}

/// The bundled series of more than one part as families of the parts list.
pub fn families() -> Vec<Family> {
    bundled()
        .iter()
        .filter(|s| s.rows.len() > 1)
        .map(|s| {
            // a series of one frequency (the clock crystals): the sizes tell the rows apart
            let same = s.rows.iter().all(|r| r.1 == s.rows[0].1);
            let members: Vec<Member> = s
                .rows
                .iter()
                .map(|(part, value, _)| {
                    let f = nominal(value).unwrap_or_default();
                    Member { name: part.clone(), key: f, label: if same { part.clone() } else { hz(f) } }
                })
                .collect();
            let range = if same { hz(members[0].key) } else { format!("周波数 ({}〜{})", hz(members[0].key), hz(members[members.len() - 1].key)) };
            Family {
                maker: s.maker.clone(),
                series: s.series.clone(),
                kind: s.kind.clone(),
                size: s.size.clone(),
                default: s.default.clone(),
                members,
                drum: if same { "型番 (缶の大きさ)" } else { "周波数" },
                drum_tip: if same {
                    "周波数はどれも 32.768 kHz (2 の 15 乗で割ると、ちょうど 1 秒) です。缶の大きさと、直列抵抗が違います。ホイール・上下のドラッグ・上下の行のクリックで回します"
                } else {
                    "発振させる周波数です。マイコンや通信の IC のデータシートに書かれた周波数に合わせます。11.0592 MHz や 14.7456 MHz は、シリアル通信の速さがちょうど割り切れる周波数です。ホイール・上下のドラッグ・上下の行のクリックで回します"
                },
                range,
                search: "水晶 水晶振動子 発振子 クリスタル crystal resonator セラロック クロック 時計 32.768kHz",
            }
        })
        .collect()
}

/// A resonator's model and notes: its table's constants and the two capacitors to the middle lead.
fn resonator(sub: &str, [f, r1, c1, c0, cl]: [f64; 5]) -> (String, Vec<String>) {
    let (c1, c0, cl) = (c1 * 1e-15, c0 * 1e-12, cl * 1e-12);
    let lm = 1.0 / ((2.0 * std::f64::consts::PI * f * 1e6).powi(2) * c1);
    let text = [
        format!(".subckt {sub} x1 gnd x2"),
        format!("* the resonator (series resonance {})", hz(f)),
        format!("Rm x1 n1 {}", g(r1, 4)),
        format!("Lm n1 n2 {}", g(lm, 6)),
        format!("Cm n2 x2 {}", g(c1, 6)),
        format!("C0 x1 x2 {}", g(c0, 6)),
        "* the two load capacitors inside".into(),
        format!("CL1 x1 gnd {}", g(cl, 4)),
        format!("CL2 x2 gnd {}", g(cl, 4)),
        format!(".ends {sub}"),
    ]
    .join("\n");
    // the resonance with nothing but its own two capacitors as the load
    let run = f * (1.0 + c1 / (c0 + cl / 2.0)).sqrt();
    let notes = vec![
        format!(
            "等価回路 (R1 = {} Ω、C1 = {} pF、C0 = {} pF、両端から中央の足へ {} pF ずつ) だけで、温度による周波数の変化は入っていません。直列共振は {}、内蔵のコンデンサだけを負荷にしたときの共振は {} です (呼びの周波数との差は、IC のピンの容量と遅れの分)。",
            g(r1, 3),
            g(c1 * 1e12, 4),
            g(c0 * 1e12, 5),
            g(cl * 1e12, 3),
            hz(f),
            hz((run * 1e3).round() / 1e3)
        ),
        "マイコンの中の発振回路 (反転アンプ) はないので、この部品だけでは発振しません。AC 解析で共振を見るか、発振回路と組んで使います。".into(),
    ];
    (text, notes)
}

/// The part of a row.
pub fn make(s: &Series, row: &TableRow) -> Result<PartDef, String> {
    let (name, value, x) = row;
    let [f, r1, c1, c0, cl] = *x;
    let nom = nominal(value).ok_or_else(|| format!("{name}: 周波数 {value} を読めません"))?;
    let sub: String = name.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect();
    let (text, mut limits) = if s.resonator {
        resonator(&sub, *x)
    } else {
        let common: fit::Common = serde_json::from_value(json!({"part": sub, "name": sub, "source": s.source})).map_err(|e| e.to_string())?;
        let fitted = fit::fit(&fit::Spec::Crystal(fit::CrystalSpec { common, f: f * 1e6, esr: r1, c0: c0 * 1e-12, c1: Some(c1 * 1e-15), cl: Some(cl * 1e-12) }))?;
        let mut notes = fitted.limits;
        // the template calls every ESR the table's max: here the series says what it is
        notes.retain(|l| !l.starts_with("ESR は"));
        (fitted.text, notes)
    };
    limits.insert(1, s.constants.clone());
    let (pins, symbol) = if s.resonator {
        (vec!["1", "2", "3"], json!([{"number": "1", "name": "X1", "side": "left"}, {"number": "2", "name": "GND", "side": "bottom"}, {"number": "3", "name": "X2", "side": "right"}]))
    } else {
        (vec!["1", "2"], json!([{"number": "1", "name": "X1", "side": "left"}, {"number": "2", "name": "X2", "side": "right"}]))
    };
    let load = if s.resonator {
        format!("負荷のコンデンサ ({} pF × 2) が中に入っているので、中央の足を GND につなぐだけで使えます", g(cl, 3))
    } else {
        format!("負荷容量 CL = {} pF: 両端から GND へ同じ値のコンデンサを 1 個ずつ付けます (目安は 2 × (CL − 浮遊容量の約 5 pF) = {} pF)", g(cl, 3), g(2.0 * (cl - 5.0), 3))
    };
    let mut rows = vec![
        json!({"name": "周波数", "value": hz(nom), "condition": s.tolerance}),
        if s.resonator { json!({"name": "内蔵の負荷容量", "value": format!("{} pF × 2", g(cl, 3))}) } else { json!({"name": "負荷容量 CL", "value": format!("{} pF", g(cl, 3))}) },
        json!({"name": "直列抵抗 R1", "value": if r1 >= 1e3 { format!("{} kΩ", g(r1 * 1e-3, 3)) } else { format!("{} Ω", g(r1, 3)) }}),
        json!({"name": "並列容量 C0", "value": format!("{} pF", g(c0, 5))}),
        json!({"name": "使える温度", "value": s.temp}),
    ];
    if !s.drive.is_empty() {
        rows.push(json!({"name": "駆動レベル", "value": s.drive}));
    }
    let mut ratings = json!({"rows": rows});
    if !s.resonator {
        ratings["load_pf"] = json!(cl);
    }
    let mut v = json!({
        "name": name,
        "category": "水晶",
        "description": format!("{} {name} {} {}。{load}。{}データシート ({}) の値の等価回路 ({})。発振回路は IC の側にあります", s.maker, s.kind, hz(nom), s.note, s.source, s.checked),
        "datasheet": s.datasheet,
        "prefix": "Y",
        "value": value,
        "glyph": "crystal",
        "pins": symbol,
        "package": s.package,
        "footprint_name": s.footprint,
        "height": s.height,
        "sim": {"kind": "subckt", "name": sub, "text": text, "pins": pins, "limits": limits, "origin": {"kind": "equivalent", "source": s.source}},
        "ratings": ratings,
    });
    if let Some(b) = &s.body {
        v["body"] = b.clone();
    }
    serde_json::from_value(v).map_err(|e| format!("{name}: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every row makes a valid part; its frequency is the one its value says (a resonator's series resonance up to 6 % below).
    #[test]
    fn every_row_makes_its_part() {
        assert_eq!(bundled().len(), BUNDLED.len());
        for s in bundled() {
            for row in &s.rows {
                let p = make(s, row).unwrap();
                assert!(!p.validate().iter().any(|i| i.error), "{}: {:?}", row.0, p.validate());
                assert!(p.footprint().unwrap().tight_pads().is_empty(), "{}", row.0);
                let off = row.2[0] / nominal(&row.1).unwrap() - 1.0;
                assert!(if s.resonator { (-0.06..0.002).contains(&off) } else { off.abs() < 1e-9 }, "{}: {off}", row.0);
            }
        }
    }

    /// The resonators' L1, parallel resonance Fa and Q against the table's own columns.
    #[test]
    fn the_constants_agree_with_the_tables_other_columns() {
        let s = bundled().iter().find(|s| s.resonator).unwrap();
        for (name, fa, l1, q) in [("CSTLS4M00G53-B0", 4135.3, 0.4611, 1220.0), ("CSTLS16M0X55-B0", 16075.0, 0.6572, 2681.0), ("CSTLS50M0X51-B0", 50193.1, 0.1856, 2107.0)] {
            let [f, r1, c1, c0, _] = s.rows.iter().find(|r| r.0 == name).unwrap().2;
            let w = 2.0 * std::f64::consts::PI * f * 1e6;
            let c1 = c1 * 1e-15;
            assert!((1e3 / (w * w * c1) / l1 - 1.0).abs() < 2e-3, "{name} L1");
            assert!((f * 1e3 * (1.0 + c1 * 1e12 / c0).sqrt() / fa - 1.0).abs() < 1e-3, "{name} Fa");
            assert!((1.0 / (w * c1 * r1) / q - 1.0).abs() < 0.03, "{name} Qm {}", 1.0 / (w * c1 * r1));
        }
    }
}
