//! Fuses that blow once, made from the makers' tables and their time-current curves: one file per series in `fuses/` (`*.fuse.json`),
//! one row per part. Bourns' chip fuses (SF-1206F fast, SF-1206S and SF-0603S-M slow) and Bel Fuse's 5 × 20 mm glass tubes (5SF fast,
//! 5ST time-lag). Like the resettable ones (`ptc.rs`), the parts are made when the library is read and are not files.
//!
//! The model melts where the data sheet's average curve says. The element's heat is a voltage x, made of I² by a chain of heat stages
//! (Foster, as a transistor's Zth), and it melts at x = 1. With a constant current I it melts at the time t where I² · Z(t) = 1, so the
//! curve itself gives Z(t) = 1 / I(t)², and `stages` fits the chain to the points read. A pulse shorter than the
//! stages needs its I²t, a run of pulses adds up with the cooling between them, and a current under the curve's end never melts it.

use crate::PartDef;
use crate::drumfam::{Family, Member};
use serde::{Deserialize, Serialize};
use serde_json::json;

/// One series: the maker's table and what all its parts share.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Series {
    pub maker: String,
    pub series: String,
    /// Time-lag ("T", slow blow) or quick acting ("F").
    pub slow: bool,
    /// "1206 (3216)".
    pub size: String,
    pub datasheet: String,
    pub source: String,
    pub checked: String,
    /// The body: length and width (mm).
    pub body: (f64, f64),
    pub height: f64,
    /// A chip's recommended lands: the gap between them, their length along the part and their width (mm).
    pub land: Option<[f64; 3]>,
    /// A cartridge's holder (two clips): the distance between its pins and their holes (mm).
    pub holder: Option<[f64; 2]>,
    /// The operating temperatures (°C).
    pub temp: (f64, f64),
    /// How the table gives the resistance ("代表、±25 %").
    pub r_note: String,
    /// What the table's I²t is measured at.
    pub i2t_at: String,
    /// The table's melting times at multiples of the rated current.
    pub time_note: String,
    /// The maker no longer makes it: what takes its place.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub end: String,
    pub rows: Vec<Row>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Row {
    pub part: String,
    /// The rated current (A): it flows on for hours.
    pub amps: f64,
    /// The cold resistance (Ω).
    pub ohms: f64,
    /// The highest voltage it may break, and the highest current it may break at it.
    pub volts: f64,
    pub breaking: f64,
    /// The typical melting I²t (A²s).
    pub i2t: f64,
    /// The voltage across it at the rated current, at most (V).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub drop: Option<f64>,
    /// The average time-current curve: (time s, current A), by time.
    pub curve: Vec<(f64, f64)>,
}

const BUNDLED: &[&str] = &[
    include_str!("../fuses/SF-0603S-M.fuse.json"),
    include_str!("../fuses/SF-1206F.fuse.json"),
    include_str!("../fuses/SF-1206S.fuse.json"),
    include_str!("../fuses/5SF.fuse.json"),
    include_str!("../fuses/5ST.fuse.json"),
];

impl Series {
    /// The bundled series (a file that does not read is a bug: the test reads them all).
    pub fn bundled() -> Vec<Series> {
        BUNDLED.iter().filter_map(|t| serde_json::from_str(t).ok()).collect()
    }

    fn kind(&self) -> &'static str {
        if self.slow { "ヒューズ (遅延形、スローブロー)" } else { "ヒューズ (速断形)" }
    }
}

/// Every part of the bundled series (made once).
pub fn bundled_parts() -> &'static [PartDef] {
    static PARTS: std::sync::OnceLock<Vec<PartDef>> = std::sync::OnceLock::new();
    PARTS.get_or_init(|| Series::bundled().iter().flat_map(|s| s.rows.iter().filter_map(move |r| make(s, r).ok())).collect())
}

/// The bundled series as families of the parts list (`drumfam`): one drum of the rated currents.
pub fn families() -> Vec<Family> {
    Series::bundled()
        .iter()
        .map(|s| {
            let (members, middle) = crate::drumfam::order(s.rows.iter().map(|r| (Member { name: r.part.clone(), key: r.amps, label: format!("{} {}V", amps(r.amps), sig(r.volts)) }, String::new())).collect());
            Family {
                maker: s.maker.clone(),
                series: s.series.clone(),
                kind: s.kind().into(),
                size: s.size.clone(),
                default: members.iter().find(|m| m.key == 1.0).map_or(middle, |m| m.name.clone()),
                range: format!("定格電流 ({}〜{})", amps(members.first().map_or(0.0, |m| m.key)), amps(members.last().map_or(0.0, |m| m.key))),
                members,
                drum: "定格電流と電圧",
                drum_tip: "定格電流 (切れずに流し続けられる電流) と、切ってよい最大の電圧。ふだん流す電流の 1.3〜2 倍のものを選びます。電源を入れたときに大きな電流が一瞬流れる回路 (大きなコンデンサ・モーター) では、遅延形にするか、突入電流の I²t より溶断の I²t が大きいものにします。ホイール・上下のドラッグ・上下の行のクリックで回します",
                search: "ヒューズ fuse 溶断 過電流 保護 電源の入口 スローブロー タイムラグ 速断 ガラス管 チップヒューズ",
            }
        })
        .collect()
}

/// Four significant figures, without trailing zeros.
fn sig(v: f64) -> String {
    if v == 0.0 {
        return "0".into();
    }
    let digits = (3 - v.abs().log10().floor() as i32).max(0) as usize;
    let s = format!("{v:.digits$}");
    if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.').to_string() } else { s }
}

fn amps(a: f64) -> String {
    if a < 1.0 { format!("{} mA", sig(a * 1000.0)) } else { format!("{} A", sig(a)) }
}

fn ohms(r: f64) -> String {
    if r < 1.0 { format!("{} mΩ", sig(r * 1000.0)) } else { format!("{} Ω", sig(r)) }
}

/// The heat stages `[R, τ]` of a row (x = 1 at the melting), slowest last: heat resistances that are not negative on time constants
/// three to two decades, least squares of the relative error. (`sch_core::zth::fit_foster` looks for few stages in a smooth Zth; a fuse's
/// curve goes over seven decades with a knee in it, and few stages went on past its end down to the rated current.)
pub fn stages(r: &Row) -> Result<Vec<[f64; 2]>, String> {
    let mut points: Vec<(f64, f64)> = r.curve.iter().map(|&(t, i)| (t, 1.0 / (i * i))).collect();
    let (Some(&(t0, _)), Some(&(t1, z1))) = (points.first(), points.last()) else { return Err(format!("{}: 曲線の点がありません", r.part)) };
    // past the curve's end the element settles: a tenth less current after a minute, little after hours
    let settled: f64 = if t1 > 1000.0 { 0.96 } else { 0.9 };
    points.push((5.0 * t1, z1 / settled.powi(2)));
    let (a, b) = ((t0 / 2.0).log10(), t1.log10());
    let n = ((b - a) * 1.4).round().max(3.0) as usize;
    let taus: Vec<f64> = (0..=n).map(|k| 10f64.powf(a + (b - a) * k as f64 / n as f64)).collect();
    let solve = |taus: &[f64]| -> Vec<f64> {
        let col: Vec<Vec<f64>> = taus.iter().map(|tau| points.iter().map(|(t, z)| (1.0 - (-t / tau).exp()) / z).collect()).collect();
        let mut x = vec![0.0; taus.len()];
        let mut left = vec![1.0; points.len()];
        // one heat resistance at a time, each to its best not below zero
        for _ in 0..4000 {
            for (x, c) in x.iter_mut().zip(&col) {
                let (up, down) = c.iter().zip(&left).fold((0.0, 0.0), |(u, d), (c, l)| (u + c * l, d + c * c));
                let new = (*x + up / down).max(0.0);
                for (l, c) in left.iter_mut().zip(c) {
                    *l -= (new - *x) * c;
                }
                *x = new;
            }
        }
        x
    };
    let mut kept = taus.clone();
    let mut x = solve(&kept);
    // a stage that adds nothing anywhere (under 1 % of the heat at its own time) is left out
    let z_at = |t: f64, x: &[f64], taus: &[f64]| x.iter().zip(taus).map(|(r, tau)| r * (1.0 - (-t / tau).exp())).sum::<f64>();
    let weak: Vec<bool> = x.iter().zip(&kept).map(|(r, tau)| r * 0.63 < 0.01 * z_at(*tau, &x, &kept)).collect();
    kept = kept.iter().zip(&weak).filter(|(_, w)| !**w).map(|(t, _)| *t).collect();
    x = solve(&kept);
    Ok(x.iter().zip(&kept).filter(|(r, _)| **r > 0.0).map(|(r, t)| [*r, *t]).collect())
}

/// The time (s) a constant current melts the model's fuse in; None when it never does.
pub fn melts_in(stages: &[[f64; 2]], i: f64) -> Option<f64> {
    let z = 1.0 / (i * i);
    if stages.iter().map(|s| s[0]).sum::<f64>() <= z {
        return None;
    }
    let (mut lo, mut hi) = (1e-12f64, 1e7f64);
    for _ in 0..200 {
        let mid = (lo * hi).sqrt();
        if sch_core::zth::zth_at(stages, mid) < z { lo = mid } else { hi = mid }
    }
    Some(hi)
}

fn model(r: &Row, stages: &[[f64; 2]]) -> (String, String) {
    let sub: String = r.part.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect();
    let never = stages.iter().map(|s| s[0]).sum::<f64>().powf(-0.5);
    let mut l = vec![
        format!(".subckt {sub} a b"),
        "* the element's heat x1 (volts) is built up by the current squared through a chain of heat stages, fitted to the data sheet's".into(),
        format!("* time-current curve: it melts at x1 = 1 (never below {}), and a latch then keeps it open", amps(never)),
        "Vs a m DC 0".into(),
        format!("Rf m n {}", sig(r.ohms)),
        "S1 n b whole 0 SWF".into(),
        ".model SWF SW(RON=10u ROFF=1G VT=0.5 VW=0.2)".into(),
        "Vh hi 0 1".into(),
        "Bs s 0 V=0.75+(V(x1)-1)".into(),
        "* set by the melting, reset only at the start (a feedback on x1 itself would be a balance the integrator can stand on)".into(),
        "Br r 0 V=1-min(time*1e6,1)".into(),
        "Ylat srlatch q whole 0 hi 60 0.75 0 0 0 s r hi 0 0".into(),
        "* cold at the start (the DC operating point is the moment the power comes on): the heat counts from time 0".into(),
        "Bq 0 x1 I=I(Vs)*I(Vs)*min(time*1e6,1)".into(),
    ];
    for (k, [rt, tau]) in stages.iter().enumerate() {
        let to = if k + 1 == stages.len() { "0".to_string() } else { format!("x{}", k + 2) };
        l.push(format!("R{0} x{0} {to} {1}", k + 1, sig(*rt)));
        l.push(format!("C{0} x{0} {to} {1}", k + 1, sig(tau / rt)));
    }
    l.push(format!(".ends {sub}"));
    (sub, l.join("\n"))
}

/// The part of a row.
pub fn make(s: &Series, r: &Row) -> Result<PartDef, String> {
    if !(r.amps > 0.0 && r.ohms > 0.0 && r.volts > 0.0 && r.curve.len() >= 4) {
        return Err(format!("{}: 定格電流・抵抗・電圧は正の数、曲線は 4 点以上にしてください", r.part));
    }
    let st = stages(r)?;
    let (sub, text) = model(r, &st);
    let (pads, tag) = match (s.land, s.holder) {
        (Some([gap, len, wid]), _) => {
            let x = ((gap + len) / 2.0 * 1000.0).round() / 1000.0;
            let pad = |pin: &str, x: f64| json!({"pin": pin, "x": x, "y": 0.0, "shape": "rect", "w": len, "h": wid});
            (vec![pad("1", -x), pad("2", x)], format!("Fuse_{}_{}_{}", s.size.split(' ').next().unwrap_or(""), s.maker, s.series))
        }
        (None, Some([pitch, drill])) => {
            let pad = |pin: &str, x: f64, shape: &str| json!({"pin": pin, "x": x, "y": 0.0, "shape": shape, "w": 2.4, "h": 2.4, "drill": drill});
            (vec![pad("1", -pitch / 2.0, "rect"), pad("2", pitch / 2.0, "circle")], "Fuse_5x20_P22.5".into())
        }
        _ => return Err(format!("{}: シリーズの表にパッド (land か holder) がありません", r.part)),
    };
    // the times a reader asks first: twice and ten times the rated current
    let at = |k: f64| melts_in(&st, r.amps * k).map_or("切れない".to_string(), |t| if t < 0.1 { format!("約 {:.2} ms", t * 1e3) } else if t < 1.0 { format!("約 {:.0} ms", t * 1e3) } else { format!("約 {:.0} s", t) });
    let kind = if s.slow { "切れるのに時間がかかる遅延形 (スローブロー) で、電源を入れた瞬間の大きな電流では切れにくい" } else { "すぐ切れる速断形で、半導体や配線を早く守る" };
    let place = if s.holder.is_some() { "ホルダーに差して使い、切れたら同じ定格のものに替える" } else { "基板にはんだ付けし、切れたら部品ごと替える" };
    let mut description = format!(
        "{} {} ヒューズ {} {} V ({})。{kind}。平均の溶断時間は 2 倍の電流で{}、10 倍で{}。抵抗 {} ({})、溶断の I²t {} A²s ({})。{place}。",
        s.maker,
        r.part,
        amps(r.amps),
        sig(r.volts),
        s.size,
        at(2.0),
        at(10.0),
        ohms(r.ohms),
        s.r_note,
        sig(r.i2t),
        s.i2t_at
    );
    if !s.end.is_empty() {
        description += &format!("このシリーズは {}。", s.end);
    }
    description += &format!("データシート ({} {}) の時間 - 電流の曲線から作った等価モデル", s.maker, s.series);
    let mut rows = vec![
        json!({"name": "定格電流", "value": amps(r.amps), "condition": "25 ℃"}),
        json!({"name": "定格電圧", "value": format!("{} V", sig(r.volts)), "condition": if s.holder.is_some() { "交流" } else { "直流" }}),
        json!({"name": "遮断容量", "value": format!("{} A", sig(r.breaking)), "condition": format!("{} V。これより大きい電流は安全に切れない", sig(r.volts))}),
        json!({"name": "抵抗", "value": ohms(r.ohms), "condition": s.r_note}),
        json!({"name": "溶断の I²t", "value": format!("{} A²s (代表)", sig(r.i2t)), "condition": s.i2t_at}),
        json!({"name": "溶断時間", "value": s.time_note, "condition": "定格電流に対する割合"}),
    ];
    if let Some(v) = r.drop {
        rows.push(json!({"name": "電圧降下", "value": format!("{} V (最大)", sig(v)), "condition": "定格電流"}));
    }
    rows.push(json!({"name": "使用温度", "value": format!("{}〜+{} ℃", sig(s.temp.0).replace('-', "−"), sig(s.temp.1)), "condition": "暑い所では流せる電流が減る"}));
    let (t0, t1) = (r.curve[0].0, r.curve[r.curve.len() - 1].0);
    let limits = vec![
        format!("データシートの表と曲線から作った等価モデルです (メーカーのモデルではありません)。出典: {}。", s.source),
        format!(
            "素子の熱を {} 段の熱抵抗と熱容量で表し、時間 - 電流の平均の曲線 ({} 点、{} s〜{} s) に合わせました。{} より小さい電流では切れません。実物の切れる時間は平均の前後に広く散らばります (同じ電流で半分〜2 倍ほど)。",
            st.len(),
            r.curve.len(),
            sig(t0),
            sig(t1),
            amps(st.iter().map(|x| x[0]).sum::<f64>().powf(-0.5))
        ),
        "電源を入れた瞬間 (DC の動作点) は冷えているものとし、熱は時刻 0 から溜まります。DC 解析では切れません。切れるかどうかは過渡解析で見ます。".into(),
        "切れたら元に戻りません (過渡解析をやり直すと、新しいヒューズから始まります)。切れるときのアークは入っていないので、定格電圧や遮断容量を超えても切れてしまいます。実物では切れずに燃えることがあります。".into(),
        "抵抗は冷えているときの値のままです (実物は温まると上がり、定格電流では電圧降下が 1.5〜3 倍になります)。周囲の温度による切れやすさの変化も入っていません。".into(),
    ];
    let v = json!({
        "name": r.part,
        "category": "保護",
        "description": description,
        "datasheet": s.datasheet,
        "prefix": "F",
        "value": amps(r.amps).replace(' ', ""),
        "glyph": "resistor",
        "pins": [{"number": "1", "name": "1", "side": "left"}, {"number": "2", "name": "2", "side": "right"}],
        "package": {"type": "explicit", "pads": pads, "holes": []},
        "footprint_name": tag,
        "height": s.height,
        "body": {"shape": "rect", "w": s.body.0, "h": s.body.1, "x": 0.0, "y": 0.0, "mark": "none"},
        "sim": {
            "kind": "subckt",
            "name": sub,
            "text": text,
            "pins": ["1", "2"],
            "limits": limits,
            "origin": {"kind": "equivalent", "source": format!("{} ({} の行と時間 - 電流の曲線)", s.source, r.part)},
        },
        "ratings": {"v_max": r.volts, "i_max": r.amps, "rows": rows},
    });
    serde_json::from_value(v).map_err(|e| format!("{}: {e}", r.part))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every table reads, every row makes a clean part, and the model's melting current is within 12 % of every point of its curve
    /// (the worst is the 5ST63-R, whose table's I²t is a quarter of what its curve ends at; the others stay within 10 %). It carries the rated current for ever.
    #[test]
    fn every_fuse_row_follows_its_curve() {
        let series = Series::bundled();
        assert_eq!(series.len(), BUNDLED.len(), "a table does not read");
        let (mut worst, mut most) = ((0.0f64, String::new()), 0);
        for s in &series {
            assert!(s.rows.windows(2).all(|w| w[0].amps < w[1].amps), "{}", s.series);
            for r in &s.rows {
                assert!(r.curve.windows(2).all(|w| w[0].0 < w[1].0 && w[0].1 > w[1].1), "{}: the curve", r.part);
                let p = make(s, r).unwrap_or_else(|e| panic!("{e}"));
                assert!(!p.has_errors(), "{}: {:?}", r.part, p.validate());
                assert!(p.footprint().unwrap().tight_pads().is_empty(), "{}", r.part);
                let st = stages(r).unwrap();
                most = most.max(st.len());
                for &(t, i) in &r.curve {
                    let e = (sch_core::zth::zth_at(&st, t).powf(-0.5) / i - 1.0).abs();
                    assert!(e < 0.1 || r.amps < 0.1, "{} at {t} s: {:.1} %", r.part, e * 100.0);
                    if e > worst.0 {
                        worst = (e, format!("{} at {t} s", r.part));
                    }
                }
                assert!(melts_in(&st, 1.15 * r.amps).is_none(), "{}: blows at 1.15 times its rating", r.part);
                assert!(melts_in(&st, 2.75 * r.amps).is_some_and(|t| t < 60.0), "{}: holds 2.75 times its rating", r.part);
            }
        }
        eprintln!("worst: {:.1} % {}, up to {most} stages", worst.0 * 100.0, worst.1);
        assert!(worst.0 < 0.12, "{worst:?}");
        assert_eq!(bundled_parts().len(), 71);
    }

    /// The table's I²t (measured at ten times the rating) is the curve's: they are printed in two places.
    #[test]
    fn the_i2t_of_the_table_is_the_curves() {
        for s in Series::bundled().iter().filter(|s| s.land.is_some()) {
            for r in &s.rows {
                let t = melts_in(&stages(r).unwrap(), if s.series == "SF-0603S-M" { (r.i2t / 1e-3).sqrt() } else { 10.0 * r.amps }).unwrap();
                let i2t = if s.series == "SF-0603S-M" { r.i2t / 1e-3 * t } else { (10.0 * r.amps).powi(2) * t };
                assert!((0.6..1.7).contains(&(i2t / r.i2t)), "{}: {i2t} against {} A2s", r.part, r.i2t);
            }
        }
    }
}
