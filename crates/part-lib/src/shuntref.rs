//! Shunt voltage references with two working leads (TI's LM4040-N, grade C): a zener's place in the circuit, with a sharp knee at 60 µA
//! and a voltage good to 0.5 %. Few rows, so the table is here; the parts are made when the library is read, and each package is one
//! row of the parts list with a drum by the voltage (`drumfam.rs`).
//!
//! The model: below its voltage the part takes the small current of figure 5-4 (4.4 µA more a volt, up to the table's typical minimum
//! operating current); at it, a conductance through the table's typical change from 1 to 15 mA.

use crate::PartDef;
use crate::drumfam::{Family, Member};
use crate::fit::num::g;
use serde_json::{Value, json};

/// One voltage: the part number's text, VR (V, at `ir_ua`), its tolerance at 25 °C (±mV, grade C), the minimum operating current typ and
/// max (µA), the change of VR from that current to 1 mA and from 1 to 15 mA (typ, mV), the dynamic impedance at 1 mA (typ, Ω), the noise
/// 10 Hz〜10 kHz (µV rms) and the temperature coefficient at 1 mA (typ, ±ppm/°C); whether it is sold in TO-92.
struct Row {
    code: &'static str,
    vr: f64,
    ir_ua: f64,
    tol_mv: f64,
    imin: (f64, f64),
    dv: (f64, f64),
    zr: f64,
    noise: f64,
    tc: f64,
    to92: bool,
}

const ROWS: &[Row] = &[
    Row { code: "2.0", vr: 2.048, ir_ua: 100.0, tol_mv: 10.0, imin: (45.0, 60.0), dv: (0.3, 2.5), zr: 0.3, noise: 35.0, tc: 15.0, to92: false },
    Row { code: "2.5", vr: 2.5, ir_ua: 100.0, tol_mv: 12.0, imin: (45.0, 60.0), dv: (0.3, 2.5), zr: 0.3, noise: 35.0, tc: 15.0, to92: true },
    Row { code: "3.0", vr: 3.0, ir_ua: 100.0, tol_mv: 15.0, imin: (47.0, 62.0), dv: (0.6, 2.7), zr: 0.4, noise: 35.0, tc: 15.0, to92: false },
    Row { code: "4.1", vr: 4.096, ir_ua: 100.0, tol_mv: 20.0, imin: (50.0, 68.0), dv: (0.5, 3.0), zr: 0.5, noise: 80.0, tc: 20.0, to92: true },
    Row { code: "5.0", vr: 5.0, ir_ua: 100.0, tol_mv: 25.0, imin: (54.0, 74.0), dv: (0.5, 3.5), zr: 0.5, noise: 80.0, tc: 20.0, to92: true },
    Row { code: "8.2", vr: 8.192, ir_ua: 150.0, tol_mv: 41.0, imin: (67.0, 91.0), dv: (0.6, 7.0), zr: 0.6, noise: 130.0, tc: 20.0, to92: false },
    Row { code: "10.0", vr: 10.0, ir_ua: 150.0, tol_mv: 50.0, imin: (75.0, 100.0), dv: (0.8, 8.0), zr: 0.7, noise: 180.0, tc: 20.0, to92: true },
];

const SHEET: &str = "https://www.ti.com/lit/ds/symlink/lm4040-n.pdf";
const SOURCE: &str = "TI LM4040-N データシート (SNOS633N、2025-08)";

/// The rows sold in a package.
fn rows(to92: bool) -> impl Iterator<Item = &'static Row> {
    ROWS.iter().filter(move |r| r.to92 || !to92)
}

fn name(r: &Row, to92: bool) -> String {
    format!("LM4040C{}-{}", if to92 { "IZ" } else { "IM3" }, r.code)
}

pub fn bundled_parts() -> &'static [PartDef] {
    static PARTS: std::sync::OnceLock<Vec<PartDef>> = std::sync::OnceLock::new();
    PARTS.get_or_init(|| [true, false].into_iter().flat_map(|p| rows(p).filter_map(move |r| make(r, p).ok())).collect())
}

pub fn families() -> Vec<Family> {
    [(true, "LM4040C (TO-92)", "TO-92 (足つき)"), (false, "LM4040C (SOT-23)", "SOT-23")]
        .into_iter()
        .map(|(p, series, size)| Family {
            maker: "TI".into(),
            series: series.into(),
            kind: "電圧基準 (シャント形、±0.5 %)".into(),
            size: size.into(),
            default: format!("LM4040C{}-2.5", if p { "IZ" } else { "IM3" }),
            members: rows(p).map(|r| Member { name: name(r, p), key: r.vr, label: format!("{} V", g(r.vr, 5)) }).collect(),
            drum: "基準の電圧",
            drum_tip: "両端に出る電圧です。2.048 V と 4.096 V は、12 ビットの ADC の 1 目盛りがちょうど 0.5 mV・1 mV になる電圧。電源の電圧はこれより高くし、抵抗を通して電流を流します。ホイール・上下のドラッグ・上下の行のクリックで回します",
            range: format!("電圧 ({}〜10 V)", if p { "2.5" } else { "2.048" }),
            search: "電圧基準 基準電圧 シャントレギュレータ リファレンス ADC LM4040 LM385 TL431 vref reference",
        })
        .collect()
}

/// The resistance above the knee (Ω): the table's typical change from 1 to 15 mA.
fn slope(r: &Row) -> f64 {
    r.dv.1 / 14.0
}

fn text(r: &Row, sub: &str) -> String {
    let rs = slope(r);
    // the table's VR is at `ir_ua`
    let at = r.vr - (r.ir_ua - r.imin.0) * 1e-6 * rs;
    [
        format!(".subckt {sub} k a"),
        "* the reference's difference from part to part (0 V; only the variation analyses move it)".into(),
        "Vtol t a DC 0".into(),
        format!("* spread Vtol {} {} vref (data sheet: grade C, +-{} mV at 25 C)", g(-r.tol_mv * 1e-3, 4), g(r.tol_mv * 1e-3, 4), g(r.tol_mv, 3)),
        format!("* below its voltage: figure 5-4's current, up to {} uA (the typical minimum operating current)", g(r.imin.0, 3)),
        format!("Bq k a I=1u*max({}-4.4*max({}-V(k,a),0),0)*step(V(k,a)-0.9,0.3)", g(r.imin.0, 4), g(r.vr, 6)),
        format!("* at its voltage: {} mV from 1 to 15 mA", g(r.dv.1, 3)),
        format!("Bz k a I=max(V(k,a)-{}-V(t,a),0)/{}", g(at, 8), g(rs, 5)),
        "* the other way round it is a diode".into(),
        "Df a k DF".into(),
        ".model DF D(IS=1e-14 N=1)".into(),
        format!(".ends {sub}"),
    ]
    .join("\n")
}

fn make(r: &Row, to92: bool) -> Result<PartDef, String> {
    let name = name(r, to92);
    let sub = name.replace(['-', '.'], "_");
    // the pins: cathode, anode, the one left open
    let (k, a, open, size) = if to92 { ("2", "3", "1", "TO-92") } else { ("1", "2", "3", "SOT-23") };
    let pad = |pin: &str, x: f64, y: f64, w: f64, h: f64| json!({"pin": pin, "x": x, "y": y, "shape": "rect", "w": w, "h": h});
    let (package, footprint): (Value, &str) = if to92 {
        let hole = |pin: &str, x: f64, shape: &str| json!({"pin": pin, "x": x, "y": 0.0, "shape": shape, "w": 1.6, "h": 1.6, "drill": 0.8});
        (json!({"type": "explicit", "pads": [hole("1", -2.54, "rect"), hole("2", 0.0, "circle"), hole("3", 2.54, "circle")]}), "TO-92_inline")
    } else {
        (json!({"type": "explicit", "pads": [pad("1", -0.95, -0.95, 0.9, 0.8), pad("2", 0.95, -0.95, 0.9, 0.8), pad("3", 0.0, 0.95, 0.9, 0.8)]}), "SOT-23")
    };
    let v = json!({
        "name": name,
        "category": "電圧基準",
        "description": format!(
            "TI {name} シャント形の電圧基準 {} V ±0.5 % ({size}、ピン{k}=K (+) {a}=A (−) {open}=開放か A へ)。ツェナーダイオードのように、電源から抵抗を通して K に電流を流すと、両端が {} V になる。抵抗は (電源の電圧 − {}) ÷ (負荷の電流 + 0.1〜1 mA) が目安で、{} µA より少ないと電圧が下がり、15 mA を越えてはいけない。ADC の基準に。ツェナーより正確で、少ない電流で済む。データシートの typ から作った等価モデル",
            g(r.vr, 5), g(r.vr, 5), g(r.vr, 5), g(r.imin.1, 3)
        ),
        "datasheet": SHEET,
        "prefix": "U",
        "value": name,
        "pins": [{"number": k, "name": "K", "side": "top"}, {"number": open, "name": "NC", "side": "left", "kind": "nc"}, {"number": a, "name": "A", "side": "bottom"}],
        "package": package,
        "footprint_name": footprint,
        "sim": {
            "kind": "subckt",
            "name": sub,
            "text": text(r, &sub),
            "pins": [k, a],
            "limits": [
                format!("データシートの表の typ から作った等価モデルです (メーカーのモデルではありません)。電圧 {} V ({} µA のとき)、1〜15 mA の変化 {} mV (傾き {} Ω)、最小の動作電流 {} µA (typ)。", g(r.vr, 5), g(r.ir_ua, 3), g(r.dv.1, 3), g(slope(r), 3), g(r.imin.0, 3)),
                "電流が足りないとき (電圧が上がりきる前) は、図 5-4 の代表特性の電流 (1 V あたり 4.4 µA) を流します。".to_string(),
                format!("電圧の個体差 (C グレード ±{} mV) は、ばらつき・最悪ケースの解析でだけ入ります。", g(r.tol_mv, 3)),
                format!("扱わないもの: 温度による変化 (typ ±{} ppm/℃。向きは個体で違う)、雑音 ({} µVrms、10 Hz〜10 kHz)、高い周波数でインピーダンスが上がること。", g(r.tc, 3), g(r.noise, 3)),
            ],
            "origin": {"kind": "equivalent", "source": SOURCE},
        },
        "ratings": {
            "i_max": 0.015,
            "t_max": 125.0,
            "p_max": if to92 { 0.55 } else { 0.306 },
            "theta_ja": if to92 { 166.0 } else { 291.9 },
            "rows": [
                {"name": "基準の電圧 VR", "value": format!("{} V ±{} mV", g(r.vr, 5), g(r.tol_mv, 3)), "condition": format!("{} µA、25 ℃ (C グレード)", g(r.ir_ua, 3))},
                {"name": "動作の電流", "value": format!("{} µA (最大) 〜 15 mA", g(r.imin.1, 3)), "condition": format!("最小の typ は {} µA", g(r.imin.0, 3))},
                {"name": "電流による変化", "value": format!("{} mV (代表)", g(r.dv.1, 3)), "condition": "1〜15 mA"},
                {"name": "動的インピーダンス", "value": format!("{} Ω (代表)", g(r.zr, 3)), "condition": "1 mA、120 Hz"},
                {"name": "温度係数", "value": format!("±{} ppm/℃ (代表)、±100 (最大)", g(r.tc, 3)), "condition": "1 mA"},
                {"name": "雑音", "value": format!("{} µVrms", g(r.noise, 3)), "condition": "10 Hz〜10 kHz"},
            ],
        },
    });
    serde_json::from_value(v).map_err(|e| format!("{name}: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_row_makes_its_parts() {
        assert_eq!(bundled_parts().len(), ROWS.len() + ROWS.iter().filter(|r| r.to92).count());
        for p in bundled_parts() {
            assert!(!p.has_errors(), "{}: {:?}", p.name, p.validate());
            assert!(p.footprint().unwrap().tight_pads().is_empty(), "{}", p.name);
        }
        // the C grade's tolerance is 0.5 %
        assert!(ROWS.iter().all(|r| (r.tol_mv / r.vr / 10.0 - 0.5).abs() < 0.03));
    }
}
