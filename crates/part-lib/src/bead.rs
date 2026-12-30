//! Chip ferrite beads made a series at a time: what holds for the whole series (the maker, the size and land, where the
//! values were read) and one row per value (the table's impedance at 100 MHz, DC resistance and rated currents, and the
//! |Z| and R curves read off the product page's chart at the same frequencies), in a `*.bead.json`
//! (`crates/part-lib/beads/`). A part number picks its row; the model is fitted to the row's curves by the bead fit of
//! `ccad fit` (`fit::emi`, L‖R‖C sections in series with the DC resistance).
//!
//! A series of many values (TDK's MMZ1608, one per material: `beads/MMZ1608.drums.json`) is one row of the parts list with a drum:
//! its parts are not files of their own but one list, `MMZ1608.parts.json`, fitted and written by the ignored test
//! `write_drum_beads` (a fit is too slow to run when the library is read).

use crate::PartDef;
use crate::drumfam::{Family, Member};
use crate::fit::emi::{AtFreq, BeadSpec, Curve};
use serde::{Deserialize, Serialize};
use serde_json::json;

/// A series (`*.bead.json`).
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Series {
    /// "Murata"
    pub maker: String,
    /// "BLM18PG"
    pub series: String,
    /// What the series is for, in the description ("電源ライン用 (大きな電流向け、直流抵抗が小さい)").
    pub feature: String,
    /// The same, short (the ratings).
    #[serde(rename = "use")]
    pub use_: String,
    /// Where the values were read.
    pub source: String,
    /// The product page, `{part}` standing for the part number.
    pub url: String,
    /// The day the values were read.
    pub checked: String,
    /// Operating temperature range (°C).
    pub temp: [f64; 2],
    /// The body (mm): length, width, height.
    pub body: Body,
    /// The lands (mm): centre from the middle, width along the part, height across.
    pub pad: Pad,
    pub footprint: String,
    /// "0603 (1608)"
    pub size: String,
    /// What the rated current is said for, when the table names no temperature ("カタログの最大"); else empty.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub rated_at: String,
    /// How the curves were read (kept with the model's remarks).
    pub reading: String,
    /// The number of L‖R‖C sections fitted to each curve.
    pub sections: usize,
    /// The frequencies (MHz) the curves were read at.
    pub freqs_mhz: Vec<f64>,
    pub rows_note: String,
    pub rows: Vec<Row>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Body {
    pub l: f64,
    pub w: f64,
    pub h: f64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Pad {
    pub x: f64,
    pub w: f64,
    pub h: f64,
}

/// One value of the series.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Row {
    pub part: String,
    /// |Z| at 100 MHz (Ω, the table's)
    pub z: f64,
    /// Its tolerance as the table words it ("±25 %", or "標準" for a typical value).
    pub tol: String,
    /// DC resistance, max (Ω)
    pub rdc: f64,
    /// Rated current at 85 °C and at 125 °C (A); the table may give only the second.
    pub i85: Option<f64>,
    pub i125: Option<f64>,
    /// The height (mm) where it is not the series'.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub h: Option<f64>,
    /// |Z| and R (Ω) at `freqs_mhz`.
    pub zc: Vec<f64>,
    pub rc: Vec<f64>,
}

const BUNDLED: &[&str] = &[include_str!("../beads/BLM18PG.bead.json"), include_str!("../beads/BLM18AG.bead.json")];

/// The series shown with a drum: their tables, and the finished parts.
const DRUMS: (&str, &str) = (include_str!("../beads/MMZ1608.drums.json"), include_str!("../beads/MMZ1608.parts.json"));

/// The parts of the series with a drum.
pub fn bundled_parts() -> &'static [PartDef] {
    static PARTS: std::sync::OnceLock<Vec<PartDef>> = std::sync::OnceLock::new();
    PARTS.get_or_init(|| serde_json::from_str(DRUMS.1).unwrap_or_default())
}

/// The series with a drum as families of the parts list.
pub fn families() -> Vec<Family> {
    Series::drums()
        .iter()
        .map(|s| {
            let members: Vec<Member> = s.rows.iter().map(|r| Member { name: r.part.clone(), key: r.z, label: format!("{} Ω ({}{})", g(r.z), amps(r.i85.or(r.i125).unwrap_or(0.0)), r.h.filter(|h| *h != s.body.h).map_or(String::new(), |h| format!("、高さ {} mm", g(h)))) }).collect();
            Family {
                maker: s.maker.clone(),
                series: s.series.clone(),
                kind: format!("フェライトビーズ ({})", s.use_),
                size: s.size.clone(),
                default: members.iter().find(|m| m.key == 120.0).or(members.get(members.len() / 2)).map(|m| m.name.clone()).unwrap_or_default(),
                range: format!("100 MHz のインピーダンス ({}〜{} Ω)", g(members[0].key), g(members[members.len() - 1].key)),
                members,
                drum: "インピーダンス (定格電流)",
                drum_tip: "100 MHz でのインピーダンスと、かっこ内は流してよい直流の電流。大きいほどノイズを止めますが、直流抵抗が増え、速い信号の角も丸くします。シリーズの最後の文字は材料で、効く周波数が違います。ホイール・上下のドラッグ・上下の行のクリックで回します",
                search: "フェライトビーズ チップビーズ ferrite bead ノイズ EMI 0603",
            }
        })
        .collect()
}

fn g(x: f64) -> String {
    let s = format!("{:.4}", x);
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s.is_empty() { "0".into() } else { s.into() }
}

/// A current as the table words it: "1.4 A", "500 mA".
fn amps(a: f64) -> String {
    if a >= 1.0 { format!("{} A", g(a)) } else { format!("{} mA", g(a * 1e3)) }
}

impl Series {
    /// The bundled series (`crates/part-lib/beads/`).
    pub fn bundled() -> Vec<Series> {
        BUNDLED.iter().map(|t| serde_json::from_str(t).expect("a bundled *.bead.json")).collect()
    }

    /// The bundled series shown with a drum.
    pub fn drums() -> &'static [Series] {
        static ALL: std::sync::OnceLock<Vec<Series>> = std::sync::OnceLock::new();
        ALL.get_or_init(|| serde_json::from_str(DRUMS.0).unwrap_or_default())
    }

    /// The bundled row of a part number (the packaging letter at the end, "#" or "D", may be left on).
    pub fn find(part: &str) -> Option<(Series, Row)> {
        let up = part.trim().trim_end_matches('#').to_ascii_uppercase();
        Series::bundled().into_iter().chain(Series::drums().iter().cloned()).find_map(|s| {
            let r = s.rows.iter().find(|r| up == r.part || (up.starts_with(&r.part) && up.len() == r.part.len() + 1))?.clone();
            Some((s, r))
        })
    }

    /// The row as the bead fit reads it (the same as a `kind: bead` fit file).
    pub fn spec(&self, r: &Row) -> BeadSpec {
        let pts = |v: &[f64]| self.freqs_mhz.iter().zip(v).map(|(f, y)| [*f, *y]).collect::<Vec<_>>();
        BeadSpec {
            common: crate::fit::Common {
                part: r.part.clone(),
                name: r.part.clone(),
                source: format!("{} {} の{}", self.maker, r.part, self.source),
                url: self.url.replace("{part}", &r.part),
                description: self.description(r),
                read: self.checked.clone(),
                remarks: vec![self.reading.clone()],
            },
            rdc: r.rdc,
            impedance: Curve { at: if self.rated_at.is_empty() { "製品ページの Z-f の図 (|Z| と R)" } else { "カタログの Z-f の図 (|Z| と R)" }.into(), points: pts(&r.zc), r: pts(&r.rc), s21_ref: None, sections: self.sections.max(1) },
            z_table: Some(AtFreq { value: r.z, f: 1e8, note: format!("表の {} Ω {} (100 MHz)", g(r.z), r.tol) }),
            i_rated: r.i85.or(r.i125),
        }
    }

    fn rated_text(&self, r: &Row) -> String {
        if let (false, Some(a)) = (self.rated_at.is_empty(), r.i85.or(r.i125)) {
            return amps(a);
        }
        match (r.i85, r.i125) {
            (Some(a), _) => format!("{} (85℃)", amps(a)),
            (None, Some(b)) => format!("{} (125℃)", amps(b)),
            _ => String::new(),
        }
    }

    pub fn description(&self, r: &Row) -> String {
        format!(
            "{} チップフェライトビーズ {}Ω (100MHz) {}。{} (定格 {}、直流抵抗 {}Ω 以下)。100MHz 付近のノイズを熱にして止める。値の違うビーズは同じシリーズ {} に {} 種 ({})。データシートのインピーダンスの曲線から作った等価モデル",
            self.maker,
            g(r.z),
            self.size,
            self.feature,
            self.rated_text(r),
            g(r.rdc),
            self.series,
            self.rows.len(),
            self.rows.iter().map(|x| format!("{}Ω", g(x.z))).collect::<Vec<_>>().join("・"),
        )
    }
}

/// The part of a bundled bead's part number: the model fitted to its curves.
pub fn make(part: &str) -> Result<PartDef, String> {
    let (s, r) = Series::find(part).ok_or_else(|| format!("{part}: 同梱のビーズのシリーズ (BLM18PG・BLM18AG) にありません"))?;
    make_in(&s, &r)
}

impl Series {
    /// A series read from a `*.bead.json` the person keeps (the same form as the bundled ones).
    pub fn from_text(text: &str) -> Result<Series, String> {
        let s: Series = serde_json::from_str(text).map_err(|e| format!("シリーズの表 (*.bead.json) として読めません: {e}"))?;
        for r in &s.rows {
            if r.zc.len() != s.freqs_mhz.len() || r.rc.len() != s.freqs_mhz.len() {
                return Err(format!("{}: 曲線の点の数 (|Z| {}・R {}) が周波数の数 {} と違います", r.part, r.zc.len(), r.rc.len(), s.freqs_mhz.len()));
            }
        }
        Ok(s)
    }

    /// The text of the series as the bundled files write it: one row per line.
    pub fn to_text(&self) -> String {
        let mut head = self.clone();
        head.rows.clear();
        let mut t = serde_json::to_string_pretty(&head).unwrap_or_default();
        // "rows": [] at the end, the rows written one per line in its place
        if let Some(i) = t.rfind("\"rows\": []") {
            t.truncate(i);
            let rows: Vec<String> = self.rows.iter().map(|r| format!("    {}", serde_json::to_string(r).unwrap_or_default())).collect();
            t += &format!("\"rows\": [\n{}\n  ]\n}}\n", rows.join(",\n"));
        }
        t
    }

    /// A row from curves read at other frequencies: |Z| and R at the series' frequencies, straight between the given points
    /// on the log axis (frequencies outside them leave the row out: the series' span must be inside the curves).
    pub fn row_from_curves(&self, part: &str, z100: f64, tol: &str, rdc: f64, i85: Option<f64>, i125: Option<f64>, z: &[(f64, f64)], r: &[(f64, f64)]) -> Result<Row, String> {
        let at = |pts: &[(f64, f64)], f: f64| -> Option<f64> {
            if let Some(p) = pts.iter().find(|p| (p.0 / f - 1.0).abs() < 1e-3) {
                return Some(p.1);
            }
            pts.windows(2).find(|w| w[0].0 <= f && f <= w[1].0).map(|w| w[0].1 + (f.ln() - w[0].0.ln()) / (w[1].0.ln() - w[0].0.ln()) * (w[1].1 - w[0].1))
        };
        let mut zc = vec![];
        let mut rc = vec![];
        for f in self.freqs_mhz.iter().map(|f| f * 1e6) {
            let miss = || format!("{part}: 曲線が {} MHz に届きません (シリーズの表は {}〜{} MHz で読みます)", g(f / 1e6), g(self.freqs_mhz[0]), g(*self.freqs_mhz.last().unwrap_or(&0.0)));
            zc.push(at(z, f).ok_or_else(miss)?);
            rc.push(at(r, f).ok_or_else(miss)?);
        }
        Ok(Row { part: part.into(), z: z100, tol: tol.into(), rdc, i85, i125, h: None, zc: zc.iter().map(|v| round4(*v)).collect(), rc: rc.iter().map(|v| round4(*v)).collect() })
    }
}

/// Four significant figures (the readings are not closer than that).
fn round4(v: f64) -> f64 {
    if v == 0.0 {
        return 0.0;
    }
    let k = 10f64.powi(3 - v.abs().log10().floor() as i32);
    (v * k).round() / k
}

/// The part of a row of a series: the model fitted to its curves.
pub fn make_in(s: &Series, r: &Row) -> Result<PartDef, String> {
    let r = r.clone();
    let part = r.part.clone();
    let spec = s.spec(&r);
    let f = crate::fit::fit(&crate::fit::Spec::Bead(spec.clone()))?;
    let mut rows = vec![
        json!({"name": "インピーダンス", "value": format!("{}Ω", g(r.z)), "condition": format!("100 MHz、{}", r.tol)}),
        json!({"name": "直流抵抗", "value": format!("{} Ω 以下", g(r.rdc)), "condition": "最大"}),
    ];
    for (i, t) in [(r.i85, "85 ℃"), (r.i125, "125 ℃")] {
        if let Some(i) = i {
            rows.push(json!({"name": "定格電流", "value": amps(i), "condition": if s.rated_at.is_empty() { t } else { &s.rated_at }}));
        }
    }
    rows.push(json!({"name": "使える温度", "value": format!("−{}〜{} ℃", g(-s.temp[0]), g(s.temp[1])), "condition": ""}));
    let p = json!({
        "name": r.part,
        "category": "ノイズ対策",
        "description": f.description,
        "prefix": "FB",
        "value": format!("{}Ω", g(r.z)),
        "glyph": "inductor",
        "pins": [{"number": "1", "name": "1", "side": "left"}, {"number": "2", "name": "2", "side": "right"}],
        "package": {"type": "explicit", "pads": [
            {"pin": "1", "x": -s.pad.x, "y": 0.0, "shape": "rect", "w": s.pad.w, "h": s.pad.h},
            {"pin": "2", "x": s.pad.x, "y": 0.0, "shape": "rect", "w": s.pad.w, "h": s.pad.h}
        ]},
        "footprint_name": s.footprint,
        "height": r.h.unwrap_or(s.body.h),
        "body": {"shape": "rect", "w": s.body.l, "h": s.body.w},
        "sim": {
            "kind": "subckt",
            "name": r.part,
            "text": f.text,
            "pins": ["1", "2"],
            "limits": f.limits,
            "origin": {"kind": "equivalent", "source": f.source}
        },
        "ratings": {"i_max": r.i85.or(r.i125), "t_max": s.temp[1], "rows": rows},
        "datasheet": f.url
    });
    serde_json::from_value(p).map_err(|e| format!("{part}: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The worst gap (%) between the model's |Z| (and R where it is a tenth of |Z| or more) and the row's curves.
    fn worst(s: &Series, r: &Row) -> f64 {
        let f = crate::fit::fit(&crate::fit::Spec::Bead(s.spec(r))).unwrap();
        f.rows.iter().filter(|x| !x.compare_only).map(|x| x.error_pct().abs()).fold(0.0, f64::max)
    }

    /// The largest gaps of the model's |Z| from the curve, and of its R, both in % of the curve's |Z| there.
    fn gaps(s: &Series, r: &Row) -> (f64, f64) {
        let f = crate::fit::fit(&crate::fit::Spec::Bead(s.spec(r))).unwrap();
        let n = s.freqs_mhz.len();
        let most = |rows: &[crate::fit::Row]| rows.iter().zip(&r.zc).map(|(x, z)| ((x.model - x.datasheet) / z * 100.0).abs()).fold(0.0, f64::max);
        (most(&f.rows[..n]), most(&f.rows[n..2 * n]))
    }

    /// Every row has its curves at every frequency, a part number made from its |Z| ("221" = 22 × 10¹ Ω), and a curve
    /// that passes the table's |Z| at 100 MHz within its tolerance.
    #[test]
    fn the_rows_are_whole_and_agree_with_their_tables() {
        for s in Series::bundled() {
            assert!(s.rows.len() >= 7, "{}", s.series);
            for r in &s.rows {
                assert_eq!((r.zc.len(), r.rc.len()), (s.freqs_mhz.len(), s.freqs_mhz.len()), "{}", r.part);
                let code = &r.part[s.series.len()..s.series.len() + 3];
                let (fig, exp): (f64, i32) = (code[..2].parse().unwrap(), code[2..].parse().unwrap());
                assert_eq!(fig * 10f64.powi(exp), r.z, "{}", r.part);
                let at100 = r.zc[s.freqs_mhz.iter().position(|f| *f == 100.0).unwrap()];
                assert!((at100 / r.z - 1.0).abs() < 0.25, "{}: {at100} Ω at 100 MHz", r.part);
                assert!(r.rc.iter().zip(&r.zc).all(|(a, b)| a <= &(b * 1.01)), "{}: R above |Z|", r.part);
            }
        }
    }

    /// The bundled beads are what `make` writes: the same file but for the model's numbers, which a fit on another system
    /// may land a little apart (then the model must still follow its curves within 10 %).
    /// To write them again: `cargo test -p part-lib write_bundled_beads -- --ignored`
    #[test]
    fn the_bundled_beads_are_made_from_their_rows() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("examples");
        let all: Vec<(Series, Row)> = Series::bundled().into_iter().flat_map(|s| s.rows.clone().into_iter().map(move |r| (s.clone(), r))).collect();
        let made = pcb_core::par::par_map(&all, |(_, r)| make(&r.part).unwrap());
        for ((s, r), p) in all.iter().zip(made) {
            let file = std::fs::read_to_string(dir.join(crate::file_name(&p.name))).unwrap_or_else(|e| panic!("{}: {e}", r.part));
            let mut was: PartDef = serde_json::from_str(&file).unwrap();
            let text = was.sim.as_ref().unwrap().text.clone();
            if text != p.sim.as_ref().unwrap().text {
                let w = worst(s, r);
                assert!(w < 10.0, "{}: the model leaves its curves by {w:.1} %", r.part);
                // the limits name the fitted values (504 nH‖25.7 Ω‖56.2 pF): they move with the model (macOS ends the search elsewhere)
                was.sim.as_mut().unwrap().limits = p.sim.as_ref().unwrap().limits.clone();
            }
            was.sim.as_mut().unwrap().text = p.sim.as_ref().unwrap().text.clone();
            assert_eq!(crate::elcap::to_text(&was), crate::elcap::to_text(&p), "{}: run write_bundled_beads", r.part);
        }
    }

    /// Every model follows its curves (|Z| everywhere, R where it is a tenth of |Z| or more) within 10 %.
    #[test]
    fn every_model_follows_its_curves() {
        let all: Vec<(Series, Row)> = Series::bundled().into_iter().flat_map(|s| s.rows.clone().into_iter().map(move |r| (s.clone(), r))).collect();
        let gaps = pcb_core::par::par_map(&all, |(s, r)| worst(s, r));
        for ((_, r), w) in all.iter().zip(gaps) {
            eprintln!("{}: {w:.1} %", r.part);
            assert!(w < 10.0, "{}: {w:.1} %", r.part);
        }
    }

    #[test]
    fn a_part_number_finds_its_row() {
        assert_eq!(Series::find("BLM18PG221SN1D").map(|x| x.1.rdc), Some(0.1));
        assert_eq!(Series::find("blm18ag102sn1#").map(|x| x.1.z), Some(1000.0));
        assert!(Series::find("BLM18PG222SN1").is_none());
        let p = make("BLM18AG471SN1").unwrap();
        assert_eq!((p.value.as_deref(), p.prefix.as_str()), (Some("470Ω"), "FB"));
        assert_eq!(p.ratings.as_ref().and_then(|r| r.i_max), Some(0.55));
    }

    /// The drums' parts on file are the tables' rows, and each table agrees with its curves: |Z| at 100 MHz within the tolerance, the
    /// part number's code, R never above |Z|. (`sim-core`'s `table_beads_follow_their_curves` measures every model.)
    #[test]
    fn the_drums_parts_are_their_rows() {
        let rows: Vec<(&Series, &Row)> = Series::drums().iter().flat_map(|s| s.rows.iter().map(move |r| (s, r))).collect();
        assert!(rows.len() > 40);
        assert_eq!(rows.iter().map(|x| x.1.part.as_str()).collect::<Vec<_>>(), bundled_parts().iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), "run write_drum_beads");
        for ((s, r), p) in rows.iter().zip(bundled_parts()) {
            assert!(!p.has_errors(), "{}: {:?}", p.name, p.validate());
            assert_eq!(p.description, s.description(r), "{}: run write_drum_beads", p.name);
            assert_eq!((r.zc.len(), r.rc.len()), (s.freqs_mhz.len(), s.freqs_mhz.len()), "{}", r.part);
            let code = &r.part[s.series.len()..s.series.len() + 3];
            assert_eq!(code[..2].parse::<f64>().unwrap() * 10f64.powi(code[2..].parse().unwrap()), r.z, "{}", r.part);
            let at100 = r.zc[s.freqs_mhz.iter().position(|f| *f == 100.0).unwrap()];
            assert!((at100 / r.z - 1.0).abs() < 0.25, "{}: {at100} Ω at 100 MHz", r.part);
            assert!(r.rc.iter().zip(&r.zc).all(|(a, b)| a <= &(b * 1.01)), "{}: R above |Z|", r.part);
        }
    }

    /// Fits every row of the drums and writes `beads/MMZ1608.parts.json`:
    /// `cargo test -p part-lib write_drum_beads -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn write_drum_beads() {
        let rows: Vec<(&Series, &Row)> = Series::drums().iter().flat_map(|s| s.rows.iter().map(move |r| (s, r))).collect();
        let made = pcb_core::par::par_map(&rows, |(s, r)| (make_in(s, r).unwrap(), gaps(s, r)));
        for (p, w) in &made {
            println!("{}: |Z| {:.1} %, R {:.1} % of |Z|", p.name, w.0, w.1);
        }
        let lines: Vec<String> = made.iter().map(|(p, _)| serde_json::to_string(p).unwrap()).collect();
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("beads/MMZ1608.parts.json");
        std::fs::write(path, format!("[\n{}\n]\n", lines.join(",\n"))).unwrap();
    }

    #[test]
    #[ignore]
    fn write_bundled_beads() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("examples");
        for s in Series::bundled() {
            for r in &s.rows {
                crate::elcap::write(&dir, &make(&r.part).unwrap()).unwrap();
            }
        }
    }
}
