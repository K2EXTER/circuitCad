//! Metal oxide varistors (surge absorbers with leads) made from the maker's table: one file per disc size in `varistors/`
//! (`*.var.json`), one row per part. Bourns MOV-10D and MOV-14D. Like the PTC tables (`ptc.rs`) the parts are made when the
//! library is read and are not files; the parts list shows a series as one row with a drum by the AC voltage (`drumfam.rs`).
//!
//! The model is I = 1 mA (V / V1mA)^n with a series resistance and the table's capacitance: through the nominal voltage at 1 mA,
//! the table's highest clamping voltage, and the right end of the V-I figure. So it lets the most voltage through that the data
//! sheet allows. The voltage at 1 mA is a source inside the model, for its ±10 % to take part in the worst-case runs.

use crate::PartDef;
use crate::drumfam::{Family, Member};
use serde::Deserialize;
use serde_json::json;

/// One disc size: the maker's table and what all its parts share.
#[derive(Clone, Debug, Deserialize)]
pub struct Series {
    pub maker: String,
    /// "MOV-14D": the start of its part numbers.
    pub series: String,
    /// The disc's nominal diameter, the coated body's highest one, the lead spacing and the thickest lead (mm).
    pub disc: f64,
    pub diameter: f64,
    pub pitch: f64,
    pub lead: f64,
    /// The highest average power (W).
    pub power_w: f64,
    pub temp: [f64; 2],
    pub datasheet: String,
    pub source: String,
    pub checked: String,
    pub default: String,
    pub rows: Vec<TableRow>,
}

/// A row as the file holds it: the part number, then AC rms and DC continuous voltage, the voltage at 1 mA, the clamping test's
/// current and highest voltage, the surge current (8/20 µs, once), the energy (J), the capacitance (pF), the thickness, the
/// leads' offset and the height (mm), and the V-I figure's right end (A, V).
pub type TableRow = (String, [f64; 13]);

const BUNDLED: &[&str] = &[include_str!("../varistors/MOV-10D.var.json"), include_str!("../varistors/MOV-14D.var.json")];

/// The bundled series (`crates/part-lib/varistors/`).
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
            let members: Vec<Member> = s.rows.iter().map(|(part, x)| Member { name: part.clone(), key: x[0], label: format!("AC {} V ({} V)", g(x[0]), g(x[2])) }).collect();
            let range = format!("使える交流電圧 ({}〜{} V)", g(members.first().map_or(0.0, |m| m.key)), g(members.last().map_or(0.0, |m| m.key)));
            Family {
                maker: s.maker.clone(),
                series: s.series.clone(),
                kind: "バリスタ (サージ吸収)".into(),
                size: format!("円板 {} mm", g(s.disc)),
                default: s.default.clone(),
                members,
                drum: "交流電圧 (1 mA の電圧)",
                drum_tip: "続けてかけてよい交流の電圧 (実効値) と、かっこ内は電流が 1 mA 流れ始める電圧。ふだんの電圧の変動 (+10 % 以上) を見込んで、それより高いものを選びます。目安は、交流 100 V に AC 140〜175 V、交流 200 V に AC 275〜300 V。高すぎると守りが弱くなります。ホイール・上下のドラッグ・上下の行のクリックで回します",
                range,
                search: "バリスタ サージ 雷 MOV 14D 10D 交流 電源の入口",
            }
        })
        .collect()
}

fn g(x: f64) -> String {
    let s = format!("{x:.4}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

fn sig(v: f64) -> String {
    crate::fit::num::g(v, 4)
}

/// (n, R) of I = 1 mA (V / V1mA)^n in series with R: through the clamping point and the figure's right end.
pub fn law(x: &[f64; 13]) -> (f64, f64) {
    let [_, _, v1, ic, vc, _, _, _, _, _, _, i2, v2] = *x;
    let (mut n, mut r) = (20.0, 0.0f64);
    for _ in 0..60 {
        n = (ic / 1e-3).ln() / ((vc - r * ic) / v1).ln();
        r = ((v2 - v1 * (i2 / 1e-3).powf(1.0 / n)) / i2).max(0.0);
    }
    (n, r.max(1e-3))
}

/// The part of a row.
pub fn make(s: &Series, row: &TableRow) -> Result<PartDef, String> {
    let (name, x) = row;
    let [vac, vdc, v1, ic, vc, imax, joule, pf, t, a, h, i2, v2] = *x;
    if !(vac > 0.0 && vac < vdc && vdc < v1 && v1 < vc && vc < v2 && pf > 0.0) {
        return Err(format!("{name}: 交流 < 直流 < 1 mA の電圧 < 制限電圧 の順になっていません"));
    }
    let (n, r) = law(x);
    let sub: String = name.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect();
    let text = [
        format!(".subckt {sub} a b"),
        format!("* I = 1 mA (V / {} V)^{} either way, {} ohm in series, {} pF across it", g(v1), sig(n), sig(r), g(pf)),
        format!("Vref vr b DC {}", g(v1)),
        format!("* spread Vref {} {} 1 mA の電圧 (data sheet: ±10 %)", g(v1 * 0.9), g(v1 * 1.1)),
        format!("Bm a m I=1m*pwrs(V(a,m)/max(V(vr,b),1),{})", sig(n)),
        format!("Cp a m {}p", g(pf)),
        format!("Rm m b {}", sig(r)),
        format!(".ends {sub}"),
    ]
    .join("\n");
    let drill = 1.2;
    let pad = 2.2;
    let hole = |pin: &str, x: f64, y: f64, shape: &str| json!({"pin": pin, "x": x, "y": y, "shape": shape, "w": pad, "h": pad, "drill": drill, "slot": 0.0, "slot_v": false});
    let line = match vac {
        v if (130.0..=180.0).contains(&v) => "交流 100 V の電源ラインに向いた電圧です。",
        v if (250.0..=320.0).contains(&v) => "交流 200 V の電源ラインに向いた電圧です。",
        _ => "",
    };
    let description = format!(
        "{} {name} バリスタ (サージ吸収素子、円板 {} mm、足つき)。交流 {} V・直流 {} V まで続けて使え、それを越える雷サージなどが来ると急に電流を流して電圧を抑える ({} A のとき最大 {} V)。{line}サージ {} A (8/20 µs、1 回)・{} J。極性はありません。必ず手前にヒューズを入れます (壊れるときは短絡し、発火することがあるため)。データシート ({}) の表と図から作った等価モデル ({})",
        s.maker, g(s.disc), g(vac), g(vdc), g(ic), g(vc), g(imax), g(joule), s.source, s.checked
    );
    let v = json!({
        "name": name,
        "category": "保護",
        "description": description,
        "datasheet": s.datasheet,
        "prefix": "RV",
        "value": name,
        "glyph": "resistor",
        "pins": [{"number": "1", "name": "1", "side": "left"}, {"number": "2", "name": "2", "side": "right"}],
        // the two leads come off the disc's two faces: they stand apart by `a` across the disc as well
        "package": {"type": "explicit", "pads": [hole("1", -s.pitch / 2.0, -a / 2.0, "rect"), hole("2", s.pitch / 2.0, a / 2.0, "circle")], "holes": []},
        "footprint_name": format!("RV_Disc_D{}_T{}_P{}", g(s.diameter), g(t), g(s.pitch)),
        "height": h,
        "body": {"shape": "rect", "w": s.diameter, "h": t, "x": 0.0, "y": 0.0},
        "sim": {
            "kind": "subckt",
            "name": sub,
            "text": text,
            "pins": ["1", "2"],
            "limits": [
                format!("電流 I = 1 mA × (V ÷ {} V)^{} と直列の抵抗 {} Ω です。1 mA の電圧の公称値と、表の制限電圧の最大 ({} A で {} V)、V-I の図の右端 ({} A で {} V、目で読んだ) を通します。守る側から見て厳しい (電圧が高く残る) 値です。", g(v1), sig(n), sig(r), g(ic), g(vc), g(i2), g(v2)),
                format!("1 mA の電圧の個体差 ±10 % ({}〜{} V) は、ばらつき・最悪ケースの解析でだけ入ります。1 mA より小さい漏れ電流は、式を延ばしたおおよその値です。", g(v1 * 0.9), g(v1 * 1.1)),
                format!("サージ電流 {} A と吸収エネルギー {} J を越えても、シミュレーションでは壊れません。繰り返しのサージで弱っていくこと、応答の遅れ (数十 ns)、足のインダクタンスも入っていません。", g(imax), g(joule)),
            ],
            "origin": {"kind": "equivalent", "source": format!("{} ({name} の行)", s.source)},
        },
        "ratings": {
            // the highest it may see all the time: the DC voltage (above the peak of the AC one)
            "v_max": vdc,
            "p_max": s.power_w,
            "t_max": s.temp[1],
            "rows": [
                {"name": "続けて使える電圧", "value": format!("交流 {} V rms・直流 {} V", g(vac), g(vdc)), "condition": "最大"},
                {"name": "バリスタ電圧 V1mA", "value": format!("{} V ±10 %", g(v1)), "condition": "直流 1 mA"},
                {"name": "制限電圧", "value": format!("{} V (最大)", g(vc)), "condition": format!("{} A、8/20 µs", g(ic))},
                {"name": "サージ電流", "value": format!("{} A", g(imax)), "condition": "8/20 µs、1 回"},
                {"name": "吸収エネルギー", "value": format!("{} J", g(joule)), "condition": "1 回"},
                {"name": "容量", "value": format!("{} pF (代表)", g(pf)), "condition": "1 kHz"},
                {"name": "使える温度", "value": format!("{}〜{} ℃", g(s.temp[0]).replace('-', "−"), g(s.temp[1])), "condition": ""},
            ],
        },
    });
    serde_json::from_value(v).map_err(|e| format!("{name}: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every row makes a valid part, its number says its voltage at 1 mA, and the law goes through its three points.
    #[test]
    fn every_row_makes_its_part() {
        let mut n = 0;
        for s in bundled() {
            for row in &s.rows {
                let p = make(s, row).unwrap();
                n += 1;
                assert!(!p.validate().iter().any(|i| i.error), "{}: {:?}", row.0, p.validate());
                let k: Vec<f64> = row.0[s.series.len()..].bytes().take(3).map(|b| f64::from(b - b'0')).collect();
                assert_eq!(row.1[2], (k[0] * 10.0 + k[1]) * 10f64.powf(k[2]), "{}", row.0);
                let (e, r) = law(&row.1);
                for (i, v) in [(1e-3, row.1[2]), (row.1[3], row.1[4]), (row.1[11], row.1[12])] {
                    let m = row.1[2] * (i / 1e-3f64).powf(1.0 / e) + r * i;
                    assert!((m / v - 1.0).abs() < 0.01, "{} at {i} A: {m} V, not {v}", row.0);
                }
                assert!((8.0..40.0).contains(&e), "{}: n = {e}", row.0);
            }
            assert!(s.rows.iter().any(|r| r.0 == s.default));
        }
        assert_eq!(n, 29 + 33);
    }
}
