//! Solid tantalum capacitors made from a maker's ratings table: one row per rating (rated voltage, capacitance, case,
//! leakage current, tan δ, ESR, ripple current at three temperatures), copied with what holds for the whole series (the
//! cases' sizes and the maker's lands, the voltage derating, the reverse voltage) into a `*.tant.json`
//! (`crates/part-lib/tantalums/`). A part number (KEMET "T491B226K016AT") picks its row. The model is Resr + C with the
//! capacitance's tolerance and the leakage as spreads (`elcap::spread_text`); the ratings carry the derating that the
//! DC ratings check holds the part to (`PartRatings::polar`).

use crate::PartDef;
use serde::{Deserialize, Serialize};
use serde_json::json;

/// What holds for the whole series, and its rows (`*.tant.json`).
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Series {
    /// "KEMET"
    pub maker: String,
    /// "T491"
    pub series: String,
    /// What the series is, in the part's description ("汎用の固体タンタル (MnO2)").
    pub feature: String,
    pub datasheet: String,
    /// The data sheet as named in the part.
    pub source: String,
    /// The day the values were checked against the data sheet.
    pub checked: String,
    /// Operating temperature range (°C).
    pub temp: [f64; 2],
    /// The temperature up to which the rated voltage holds (°C).
    pub rated_temp: f64,
    /// The leakage current's rule as the data sheet words it ("0.01 CV か 0.5 µA の大きいほう").
    pub leak_text: String,
    /// Minutes after the rated voltage is applied that the leakage is given for.
    pub leak_minutes: f64,
    /// The recommended highest working voltage as a share of the rated one, by temperature: (up to °C, share).
    pub work: Vec<(f64, f64)>,
    /// The reverse voltage it takes for a short time as a share of the rated one: (at °C, share).
    pub reverse: Vec<(f64, f64)>,
    /// The surge voltage as a multiple of the rated one (at the rated temperature).
    pub surge: f64,
    /// The ripple current's multiplier by temperature: (°C, multiplier).
    pub ripple_k: Vec<(f64, f64)>,
    pub cases: Vec<Case>,
    /// How the part number is completed (tolerance letter, termination), for the description.
    pub order_note: String,
    /// The part numbers bundled with the program.
    pub bundle: Vec<String>,
    /// Shop numbers checked on the shop's page: part number → shop → its number there.
    pub shops: std::collections::BTreeMap<String, std::collections::BTreeMap<String, String>>,
    /// What the columns of `rows` are.
    pub rows_note: String,
    /// The table: rated voltage, µF, case code, leakage µA, tan δ %, ESR Ω, ripple mA rms at the temperatures of
    /// `ripple_k`.
    pub rows: Vec<TableRow>,
}

/// A case: its code, EIA size, body (length, width, height, the highest height) and the maker's land (the median,
/// density level B: each land's width across and length along the part, and the gap between the two), all mm; the
/// highest power the case may dissipate (mW at 25 °C).
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Case {
    pub code: String,
    pub eia: String,
    pub l: f64,
    pub w: f64,
    pub h: f64,
    pub h_max: f64,
    pub land_w: f64,
    pub land_l: f64,
    pub land_s: f64,
    pub p_max_mw: f64,
    /// Where the land comes from when it is not the maker's Table 2.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub land_note: String,
}

/// A row as the series' file holds it (the columns of `Series::rows`).
pub type TableRow = (f64, f64, String, f64, f64, f64, f64, f64, f64);

/// One rating of the table.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub volts: f64,
    pub cap_uf: f64,
    pub case: String,
    pub leak_ua: f64,
    pub df_pct: f64,
    pub esr: f64,
    /// Ripple current (A rms, 100 kHz) at each temperature of the series' `ripple_k`.
    pub ripple_a: Vec<f64>,
}

const BUNDLED: &[&str] = &[include_str!("../tantalums/T491.tant.json")];

impl Series {
    /// The bundled series (`crates/part-lib/tantalums/`).
    pub fn bundled() -> Vec<Series> {
        BUNDLED.iter().filter_map(|t| serde_json::from_str(t).ok()).collect()
    }

    /// The bundled series a part number starts with.
    pub fn for_part(part: &str) -> Option<Series> {
        let up = part.trim().to_ascii_uppercase();
        Series::bundled().into_iter().find(|s| !s.series.is_empty() && up.starts_with(&s.series.to_ascii_uppercase()))
    }

    pub fn rows(&self) -> Vec<Row> {
        self.rows
            .iter()
            .map(|r| Row { volts: r.0, cap_uf: r.1, case: r.2.clone(), leak_ua: r.3, df_pct: r.4, esr: r.5, ripple_a: vec![r.6 / 1e3, r.7 / 1e3, r.8 / 1e3] })
            .collect()
    }

    fn case(&self, code: &str) -> Option<&Case> {
        self.cases.iter().find(|c| c.code == code)
    }

    /// The part number of a row with a tolerance letter (K ±10 %, M ±20 %) and the tin termination: "T491B226K016AT".
    pub fn part_number(&self, r: &Row, tol: char) -> String {
        format!("{}{}{}{tol}{}AT", self.series, r.case, cap_code(r.cap_uf), volt_code(r.volts))
    }

    /// A part number's row and tolerance (%).
    pub fn find(&self, part: &str) -> Option<(Row, f64)> {
        let up = part.trim().to_ascii_uppercase();
        let rest = up.strip_prefix(&self.series.to_ascii_uppercase())?;
        let tol = match rest.chars().nth(4)? {
            'K' => 10.0,
            'M' => 20.0,
            _ => return None,
        };
        let row = self.rows().into_iter().find(|r| rest.starts_with(&format!("{}{}", r.case, cap_code(r.cap_uf))) && rest[5..].starts_with(&volt_code(r.volts)))?;
        Some((row, tol))
    }
}

/// Every row of the bundled series' tables as a part (±10 %, the K part number), made once when the library is read.
pub fn bundled_parts() -> &'static [PartDef] {
    static PARTS: std::sync::OnceLock<Vec<PartDef>> = std::sync::OnceLock::new();
    PARTS.get_or_init(|| Series::bundled().iter().flat_map(|s| s.rows().into_iter().filter_map(move |r| make_row(s, &s.part_number(&r, 'K'), &r, 10.0).ok())).collect())
}

/// The capacitance's code in pF: two figures and the number of zeros (22 µF → "226", 3.3 µF → "335").
pub fn cap_code(uf: f64) -> String {
    let pf = (uf * 1e6).round();
    let zeros = (pf.log10().floor() as i32 - 1).max(0);
    let figures = (pf / 10f64.powi(zeros)).round() as i64;
    format!("{figures:02}{zeros}")
}

/// The rated voltage's code: "2R5" for 2.5 V, else three digits of the whole volts ("006" for 6.3 V).
pub fn volt_code(v: f64) -> String {
    if v.fract().abs() > 1e-9 && v < 10.0 && (v - 6.3).abs() > 1e-9 { format!("{}R{}", v.trunc() as i64, ((v.fract() * 10.0).round()) as i64) } else { format!("{:03}", v.trunc() as i64) }
}

fn g(x: f64) -> String {
    let s = format!("{x:.4}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

fn pct(x: f64) -> String {
    g(x * 100.0)
}

/// The part for a part number of the series.
pub fn make(s: &Series, part: &str) -> Result<PartDef, String> {
    let (r, tol) = s.find(part).ok_or_else(|| format!("{part}: {} の表にありません (容量・ケース・定格電圧と、K か M の許容差を確かめてください)", s.series))?;
    make_row(s, part, &r, tol)
}

/// The part for a row of the table under its part number (`tol` %).
fn make_row(s: &Series, part: &str, r: &Row, tol: f64) -> Result<PartDef, String> {
    let err = |what: &str| format!("{part}: {what}");
    let c = s.case(&r.case).ok_or_else(|| err(&format!("ケース {} の大きさとランドが、シリーズの表 (cases) にありません", r.case)))?;
    let name = part.trim().to_ascii_uppercase();
    let value = format!("{}u", g(r.cap_uf));
    let pitch = ((c.land_s + c.land_l) * 1000.0).round() / 1000.0;
    // the reverse voltage at 25 °C, the working voltage up to the rated temperature
    let work = s.work.first().map_or(0.5, |w| w.1);
    let reverse = s.reverse.first().map_or(0.15, |w| w.1);
    let ripple = |i: usize| r.ripple_a.get(i).map_or(String::new(), |a| g(a * 1e3));
    let temps: Vec<String> = s.ripple_k.iter().map(|k| g(k.0)).collect();
    let df_esr = r.df_pct / 100.0 / (2.0 * std::f64::consts::PI * 120.0 * r.cap_uf * 1e-6);
    let desc = format!(
        "{maker} {series} {feature} {cap} µF ±{tol} % {v} V (ケース {code}、EIA {eia}、{l} × {w} × {h} mm)。ESR {esr} Ω 以下 (100 kHz・25 ℃)、漏れ電流 {leak} µA 以下、許容リップル電流 {r25} mA rms (100 kHz・25 ℃)。極性があります: 1 番ピン (本体の帯の側) が +。逆につなぐと壊れます。使う電圧は定格の {work} % 以下 ({rt} ℃まで) が推奨です。{land}。{order}{source} で確かめた ({checked})",
        maker = s.maker,
        series = s.series,
        feature = s.feature,
        cap = g(r.cap_uf),
        tol = g(tol),
        v = g(r.volts),
        code = c.code,
        eia = c.eia,
        l = g(c.l),
        w = g(c.w),
        h = g(c.h),
        esr = g(r.esr),
        leak = g(r.leak_ua),
        r25 = ripple(0),
        work = pct(work),
        rt = g(s.rated_temp),
        land = if c.land_note.is_empty() { "ランドは KEMET の Table 2 の Level B (標準)" } else { &c.land_note },
        order = s.order_note,
        source = s.source,
        checked = s.checked,
    );
    let work_text = s.work.iter().map(|(t, k)| format!("{} ℃まで {} %", g(*t), pct(*k))).collect::<Vec<_>>().join("・");
    let reverse_text = s.reverse.iter().map(|(t, k)| format!("{} ℃で {} %", g(*t), pct(*k))).collect::<Vec<_>>().join("・");
    let ripple_text = temps.iter().enumerate().map(|(i, t)| format!("{} ℃で {}", t, ripple(i))).collect::<Vec<_>>().join("・");
    let rows = vec![
        json!({"name": "ESR", "value": format!("{} Ω 以下", g(r.esr)), "condition": "100 kHz・25 ℃"}),
        json!({"name": "tanδ", "value": format!("{} % 以下", g(r.df_pct)), "condition": "120 Hz・25 ℃"}),
        json!({"name": "漏れ電流", "value": format!("{} µA 以下 ({})", g(r.leak_ua), s.leak_text), "condition": format!("定格電圧で {} 分後・25 ℃", g(s.leak_minutes))}),
        json!({"name": "許容リップル電流", "value": format!("{ripple_text} mA rms"), "condition": "100 kHz"}),
        json!({"name": "推奨の使う電圧", "value": format!("定格の {work_text}"), "condition": "メーカーの推奨 (電源の突入電流と電圧の山でショートしないように)"}),
        json!({"name": "逆電圧", "value": format!("定格の {reverse_text}"), "condition": "短い時間だけ。続けてかけない"}),
        json!({"name": "サージ電圧", "value": format!("{} V", g(r.volts * s.surge)), "condition": format!("{} ℃、定格の {} 倍", g(s.rated_temp), g(s.surge))}),
        json!({"name": "損失の上限", "value": format!("{} mW", g(c.p_max_mw)), "condition": "25 ℃、20 ℃上がるまで"}),
        json!({"name": "使える温度", "value": format!("{}〜{} ℃ (定格電圧は {} ℃まで)", g(s.temp[0]).replace('-', "−"), g(s.temp[1]), g(s.rated_temp)), "condition": ""}),
    ];
    let model = crate::elcap::spread_text(&format!(".subckt {name} 1 2\nResr 1 n_c {}\nC1 n_c 2 {value}\n.ends", g(r.esr)), r.cap_uf, tol, Some(r.leak_ua), r.volts);
    // the ripple rating: the value at the rated temperature (85 °C), which holds below it
    let i85 = s.ripple_k.iter().position(|k| (k.0 - s.rated_temp).abs() < 0.5).and_then(|i| r.ripple_a.get(i).copied()).or(r.ripple_a.first().copied()).unwrap_or(0.0);
    let part = json!({
        "name": name,
        "category": "コンデンサ",
        "description": desc,
        "datasheet": s.datasheet,
        "prefix": "C",
        "value": value,
        "pins": [{"number": "1", "name": "1", "side": "left"}, {"number": "2", "name": "2", "side": "right"}],
        "package": {"type": "chip2", "pitch": pitch, "pad_len": c.land_l, "pad_width": c.land_w},
        "footprint_name": format!("CT_{}", c.eia),
        "height": c.h_max,
        "body": {"shape": "rect", "w": c.l, "h": c.w, "x": 0.0, "y": 0.0, "mark": "bar", "mark_pin": "1"},
        "sim": {
            "kind": "subckt",
            "element": "",
            "name": name,
            "text": model,
            "pins": ["1", "2"],
            "params": {},
            "limits": [
                format!("ESR はデータシートの 100 kHz・25 ℃の最大値 {} Ω を、全部の周波数で一定にしています。低い周波数では大きくなります (120 Hz の tanδ {} % からは {} Ω)。実物の標準の値は最大値より小さく、温度でも変わります。", g(r.esr), g(r.df_pct), g(df_esr)),
                "ESL (自己インダクタンス) はデータシートに無いので入れていません。数 MHz より上では実物と違います。".to_string(),
                crate::elcap::spread_note(tol, &s.leak_text, Some(r.leak_ua), r.volts),
                format!("極性と電圧は、シミュレーションでは止まりません。DC の動作点の「部品の定格」で、定格の {} % を超える電圧と逆向きの電圧を指摘します。", pct(work)),
            ],
            "origin": {"kind": "equivalent", "source": format!("{} {} の{}の容量・ESR・漏れ電流", s.maker, s.series, s.source)}
        },
        "ratings": {
            "v_max": r.volts,
            "t_max": s.temp[1],
            "rows": rows,
            "ripple": {"i_rms": i85, "freq_hz": 100e3},
            "polar": {"work": work, "reverse": reverse}
        },
        "glyph": "electrolytic",
        "shops": s.shops.get(&name).cloned().unwrap_or_default()
    });
    serde_json::from_value(part).map_err(|e| err(&e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t491() -> Series {
        Series::for_part("T491B226K016AT").unwrap()
    }

    #[test]
    fn codes_of_capacitance_and_voltage() {
        assert_eq!([cap_code(22.0), cap_code(3.3), cap_code(100.0), cap_code(0.1), cap_code(1.0)], ["226", "335", "107", "104", "105"]);
        assert_eq!([volt_code(2.5), volt_code(6.3), volt_code(4.0), volt_code(16.0), volt_code(50.0)], ["2R5", "006", "004", "016", "050"]);
    }

    /// Every row of the table makes its own part number back, and the leakage is the series' rule (0.01 CV, 0.5 µA at
    /// least) as the table prints it (to 0.1 µA).
    #[test]
    fn the_table_reads_back_and_its_leakage_is_the_rule() {
        let s = t491();
        let rows = s.rows();
        assert!(rows.len() > 380, "{}", rows.len());
        for r in &rows {
            let pn = s.part_number(r, 'K');
            assert_eq!(s.find(&pn).map(|f| f.0), Some(r.clone()), "{pn}");
            assert!(((0.01 * r.cap_uf * r.volts).max(0.5) - r.leak_ua).abs() < 0.051, "{pn}: {}", r.leak_ua);
        }
    }

    #[test]
    fn a_part_is_its_rows_values() {
        let s = t491();
        let p = make(&s, "T491B226K016AT").unwrap();
        assert_eq!(p.value.as_deref(), Some("22u"));
        let sim = p.sim.as_ref().unwrap();
        assert!(sim.text.contains("Resr 1 n_c 2.2\nC1 n_c 2 22u"), "{}", sim.text);
        assert!(sim.text.contains("* spread C1 19.8u 24.2u") && sim.text.contains("Rleak n_c 2 1T"), "{}", sim.text);
        let r = p.ratings.as_ref().unwrap();
        assert_eq!((r.v_max, r.polar.as_ref().map(|p| (p.work, p.reverse))), (Some(16.0), Some((0.5, 0.15))));
        assert_eq!(r.ripple.as_ref().map(|r| r.i_rms), Some(0.177));
        assert_eq!(p.footprint_name.as_deref(), Some("CT_3528-21"));
        assert!(p.description.contains("漏れ電流 3.5 µA 以下"), "{}", p.description);
        // ±20 %, and a part the table does not have
        assert!(make(&s, "T491B226M016AT").unwrap().sim.unwrap().text.contains("* spread C1 17.6u 26.4u"));
        assert!(make(&s, "T491B227K016AT").is_err());
        // the data sheet's Table 2 has no E: its land is D's (the same length and terminals) with the terminal's own width
        let e = make(&s, "T491E477K006AT").unwrap();
        assert_eq!(e.footprint_name.as_deref(), Some("CT_7360-38"));
        assert!(e.description.contains("ケース E が無い"), "{}", e.description);
        assert_eq!(e.package, crate::PackageSpec::Chip2 { pitch: 6.24, pad_len: 2.37, pad_width: 4.13 });
        // the low-profile and tall cases have them
        let x = make(&s, "T491X337K004AT").unwrap();
        assert_eq!(x.footprint_name.as_deref(), Some("CT_7343-43"));
        assert_eq!(make(&s, "T491T226K004AT").unwrap().footprint_name.as_deref(), Some("CT_3528-12"));
    }

    /// The bundled T491 parts are what `make` writes. To write them again after a change:
    /// `cargo test -p part-lib write_bundled_tantalums -- --ignored`
    #[test]
    fn the_bundled_tantalums_are_made_from_the_table() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("examples");
        for s in Series::bundled() {
            assert!(!s.bundle.is_empty());
            for pn in &s.bundle {
                let p = make(&s, pn).unwrap();
                let file = std::fs::read_to_string(dir.join(crate::file_name(&p.name))).unwrap_or_else(|e| panic!("{pn}: {e}"));
                // a Windows checkout may hold the file with CR LF (as the tests of `elcap.rs` and `coil.rs` allow for)
                assert_eq!(file.replace("\r\n", "\n"), crate::elcap::to_text(&p), "{pn}: run write_bundled_tantalums");
            }
        }
    }

    #[test]
    #[ignore]
    fn write_bundled_tantalums() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("examples");
        for s in Series::bundled() {
            for pn in &s.bundle {
                crate::elcap::write(&dir, &make(&s, pn).unwrap()).unwrap();
            }
        }
    }
}
