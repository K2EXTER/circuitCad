//! Resettable fuses (PTC) made from the makers' tables: one file per series in `ptcs/` (`*.ptc.json`), one row per part. Bel
//! Fuse's polymer chips (0ZCM 0603 … 0ZCF 2920) and Murata's ceramic chip POSISTORs for overcurrent protection (PRG18BC,
//! PRG21AR, PRG21BC). Like the capacitor tables (`elcap.rs`), the parts are made when the library is read and are not files.
//!
//! The model is the one of the bundled MF-MSMF150/24X: a heat node x (volts) fed by the power the part takes and leaking away
//! (time constant τ); at x = 1 (the power at the middle of the hold and trip currents) a latch trips it, and below x = 0.5 it
//! resets. Tripped, its resistance rises to keep the power near the table's typical tripped power. τ comes from the table's
//! trip time at one current (Bel: "Max Time to Trip"; Murata gives none in the specification, so one point read off its
//! catalogue's curve is used for all its parts, `trip_point`).

use crate::PartDef;
use serde::{Deserialize, Serialize};
use serde_json::json;

/// One series: the maker's table and what all its parts share.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Series {
    pub maker: String,
    pub series: String,
    /// "polymer" (a polymer PTC, Bel Fuse) or "ceramic" (a ceramic PTC thermistor, Murata's POSISTOR).
    pub kind: String,
    /// "1206 (3216)".
    pub size: String,
    pub datasheet: String,
    /// Where the numbers were read (kept as the model's origin).
    pub source: String,
    /// The body: length and width (mm).
    pub body: (f64, f64),
    /// The recommended lands: the gap between them, their length along the part and their width (mm).
    pub land: (f64, f64, f64),
    /// The operating temperatures (°C).
    pub temp: (f64, f64),
    /// The hold current at 85 °C as a share of the 23 °C one (%), for the rows whose hold current is up to the first number
    /// (Bel's derating table groups its parts so).
    #[serde(default)]
    pub derate85: Vec<(f64, f64)>,
    /// When the rows give no trip time: (the current as a multiple of the trip current, the time in seconds) for every row.
    #[serde(default)]
    pub trip_point: Option<(f64, f64)>,
    /// Where `trip_point` was read.
    #[serde(default)]
    pub trip_note: String,
    pub rows: Vec<Row>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Row {
    pub part: String,
    /// The hold current (A): it flows on without tripping (23 °C for Bel, 25 °C for Murata).
    pub hold: f64,
    /// The trip current (A): it trips at this current or more.
    pub trip: f64,
    /// The highest voltage it may stand when tripped (V DC).
    pub vmax: f64,
    /// The highest fault current it may break (A).
    pub imax: f64,
    /// The typical power it takes while tripped (W); none: the power at which it trips.
    #[serde(default)]
    pub pd: Option<f64>,
    /// The table's trip time: (current A, at most this many seconds).
    #[serde(default)]
    pub test: Option<(f64, f64)>,
    /// The resistance before it has tripped (Bel: the minimum; Murata: the nominal at 25 °C) (Ω).
    pub rmin: f64,
    /// The highest resistance an hour after it tripped and cooled (Bel) (Ω).
    #[serde(default)]
    pub rmax: Option<f64>,
    /// The tolerance of `rmin` (%), when it is a nominal value (Murata).
    #[serde(default)]
    pub r_tol: Option<f64>,
    /// The height above the board (mm).
    pub height: f64,
    /// The hold current at higher temperatures: (°C, A).
    #[serde(default)]
    pub hot: Vec<(f64, f64)>,
    /// The trip current at lower temperatures: (°C, A).
    #[serde(default)]
    pub cold: Vec<(f64, f64)>,
}

const BUNDLED: &[&str] = &[
    include_str!("../ptcs/0ZCM.ptc.json"),
    include_str!("../ptcs/0ZCK.ptc.json"),
    include_str!("../ptcs/0ZCJ.ptc.json"),
    include_str!("../ptcs/0ZCH.ptc.json"),
    include_str!("../ptcs/0ZCG.ptc.json"),
    include_str!("../ptcs/0ZCN.ptc.json"),
    include_str!("../ptcs/0ZCF.ptc.json"),
    include_str!("../ptcs/PRG18BC.ptc.json"),
    include_str!("../ptcs/PRG21AR.ptc.json"),
    include_str!("../ptcs/PRG21BC.ptc.json"),
];

impl Series {
    /// The bundled series (a file that does not read is a bug: the test reads them all).
    pub fn bundled() -> Vec<Series> {
        BUNDLED.iter().filter_map(|t| serde_json::from_str(t).ok()).collect()
    }
}

/// Every part of the bundled series (made once).
pub fn bundled_parts() -> &'static [PartDef] {
    static PARTS: std::sync::OnceLock<Vec<PartDef>> = std::sync::OnceLock::new();
    PARTS.get_or_init(|| Series::bundled().iter().flat_map(|s| s.rows.iter().filter_map(move |r| make(s, r).ok())).collect())
}

/// One part number of a series' family, as the library card's drum lists it.
#[derive(Clone, Debug, PartialEq)]
pub struct Member {
    pub name: String,
    pub hold: f64,
    /// The drum's row: "500 mA 16V" (with the height when two rows would read the same: 0ZCM0008FF2G and FA2G).
    pub label: String,
}

/// A bundled series as one row of the parts list: its part numbers by hold current.
#[derive(Clone, Debug, PartialEq)]
pub struct Family {
    pub maker: String,
    pub series: String,
    /// "復帰形ヒューズ (ポリマー PTC)" or "過電流保護用 PTC サーミスタ (ポジスタ)".
    pub kind: &'static str,
    pub size: String,
    /// The part shown for the series until another is picked: the one in the middle of the hold currents.
    pub default: String,
    /// By hold current, then voltage.
    pub members: Vec<Member>,
}

/// The bundled series as families (made once).
pub fn families() -> &'static [Family] {
    static FAMILIES: std::sync::OnceLock<Vec<Family>> = std::sync::OnceLock::new();
    FAMILIES.get_or_init(|| {
        Series::bundled()
            .iter()
            .map(|s| {
                let mut rows: Vec<&Row> = s.rows.iter().collect();
                rows.sort_by(|a, b| a.hold.total_cmp(&b.hold).then(a.vmax.total_cmp(&b.vmax)).then(a.part.cmp(&b.part)));
                let base = |r: &Row| format!("{} {}V", amps(r.hold), sig(r.vmax));
                let members: Vec<Member> = rows
                    .iter()
                    .map(|r| {
                        let twin = rows.iter().any(|o| o.part != r.part && base(o) == base(r));
                        let label = if twin { format!("{} 高さ{}mm", base(r), sig(r.height)) } else { base(r) };
                        Member { name: r.part.clone(), hold: r.hold, label }
                    })
                    .collect();
                let kind = if s.kind == "ceramic" { "過電流保護用 PTC サーミスタ (ポジスタ)" } else { "復帰形ヒューズ (ポリマー PTC)" };
                let maker = if s.maker == "Murata" { "村田製作所".to_string() } else { s.maker.clone() };
                let default = members.get(members.len() / 2).map(|m| m.name.clone()).unwrap_or_default();
                Family { maker, series: s.series.clone(), kind, size: s.size.clone(), default, members }
            })
            .collect()
    })
}

/// The family and member a part name belongs to.
pub fn member(name: &str) -> Option<(&'static Family, &'static Member)> {
    static INDEX: std::sync::OnceLock<std::collections::HashMap<String, (usize, usize)>> = std::sync::OnceLock::new();
    let index = INDEX.get_or_init(|| families().iter().enumerate().flat_map(|(f, x)| x.members.iter().enumerate().map(move |(m, y)| (y.name.clone(), (f, m)))).collect());
    let &(f, m) = index.get(name)?;
    Some((&families()[f], &families()[f].members[m]))
}

/// A hold current as the list shows it ("500 mA", "1.1 A").
pub fn hold_text(a: f64) -> String {
    amps(a)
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

/// "0.5 A" / "330 mA".
fn amps(a: f64) -> String {
    if a < 1.0 { format!("{} mA", sig(a * 1000.0)) } else { format!("{} A", sig(a)) }
}

fn ohms(r: f64) -> String {
    format!("{} Ω", sig(r))
}

/// The model's numbers for a row: (power at which it trips W, time constant s, tripped power W, resistance floor when tripped Ω).
pub fn heat(s: &Series, r: &Row) -> Result<(f64, f64, f64, f64), String> {
    let ith = (r.hold + r.trip) / 2.0;
    let pth = ith * ith * r.rmin;
    let (i, t) = match (r.test, s.trip_point) {
        (Some(p), _) => p,
        (None, Some((k, t))) => (k * r.trip, t),
        (None, None) => return Err(format!("{}: 切れる時間がありません (行の test か、シリーズの trip_point)", r.part)),
    };
    let p = i * i * r.rmin;
    if p <= pth {
        return Err(format!("{}: 切れる時間の電流 {} が、切れる電力の電流 {} より小さい", r.part, amps(i), amps(ith)));
    }
    let tau = t / (1.0 / (1.0 - pth / p)).ln();
    Ok((pth, tau, r.pd.unwrap_or(pth), r.rmax.unwrap_or(r.rmin)))
}

fn model(s: &Series, r: &Row) -> Result<(String, String), String> {
    let (pth, tau, pd, floor) = heat(s, r)?;
    let sub: String = r.part.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect();
    let rl = 1.0 / pth;
    let (r0, flo, pd) = (sig(r.rmin), sig(floor), sig(pd));
    let text = [
        format!(".subckt {sub} a b"),
        format!("* heat x (volts) builds up from the power the part takes and leaks away (time constant {} s); it trips at x = 1", sig(tau)),
        format!("* ({} W: between the hold current {} and the trip current {} at {r0} ohm) and resets below x = 0.5", sig(pth), amps(r.hold), amps(r.trip)),
        format!("* (the power taken away); tripped, the resistance rises to keep its power near {pd} W (at least {flo} ohm)"),
        "Vs a m DC 0".into(),
        format!("B1 m b I=V(m,b)/({r0}+V(q)*(max({flo},V(m,b)*V(m,b)/{pd})-{r0}))"),
        "* cold at the start (the DC operating point is the moment the power comes on): the heat counts from time 0".into(),
        "Bq 0 x I=V(m,b)*I(Vs)*min(time*1e6,1)".into(),
        format!("Cx x 0 {}", sig(tau / rl)),
        format!("Rl x 0 {}", sig(rl)),
        "Bs s 0 V=0.75+(V(x)-1)".into(),
        "Br r 0 V=0.75+(0.5-V(x))*2".into(),
        "Vh hi 0 1".into(),
        "Ylat srlatch q qb 0 hi 60 0.75 0 0 0 s r hi 0 0".into(),
        format!(".ends {sub}"),
    ];
    Ok((sub, text.join("\n")))
}

/// The hold current at 85 °C from the series' derating (Bel), or the row's own (Murata).
fn hold_hot(s: &Series, r: &Row) -> Option<(f64, f64)> {
    if let Some(&(t, a)) = r.hot.last() {
        return Some((t, a));
    }
    s.derate85.iter().find(|(upto, _)| r.hold <= *upto + 1e-9).map(|(_, pct)| (85.0, r.hold * pct / 100.0))
}

/// The part of a row.
pub fn make(s: &Series, r: &Row) -> Result<PartDef, String> {
    if !(r.hold > 0.0 && r.trip > r.hold && r.rmin > 0.0 && r.height > 0.0) {
        return Err(format!("{}: 保持電流 < 切れる電流、抵抗と高さは正の数にしてください", r.part));
    }
    let (sub, text) = model(s, r)?;
    let (pth, tau, pd, floor) = heat(s, r)?;
    let ceramic = s.kind == "ceramic";
    let (gap, len, wid) = s.land;
    let x = gap / 2.0 + len / 2.0;
    let x = (x * 1000.0).round() / 1000.0;
    let pad = |pin: &str, x: f64| json!({"pin": pin, "x": x, "y": 0.0, "shape": "rect", "w": len, "h": wid});
    let maker = if s.maker == "Murata" { "村田製作所" } else { s.maker.as_str() };
    let what = if ceramic {
        format!("チップ形の過電流保護用 PTC サーミスタ (ポジスタ、セラミック、{} の面実装、{} V)", s.size, sig(r.vmax))
    } else {
        format!("復帰形ヒューズ (ポリマー PTC、{} の面実装、{} V)", s.size, sig(r.vmax))
    };
    let hot = hold_hot(s, r).map(|(t, a)| format!("{} ℃ では {} まで (暑い所では早く切れる)。", sig(t), amps(a))).unwrap_or_default();
    let trip_time = match r.test {
        Some((i, t)) => format!("{} で {} s 以内に切れる (表の最大)。", amps(i), sig(t)),
        None => String::new(),
    };
    let resist = match (r.rmax, r.r_tol) {
        (Some(mx), _) => format!("抵抗 {}～{}", sig(r.rmin), ohms(mx)),
        (None, Some(tol)) => format!("抵抗 {} ±{} %", ohms(r.rmin), sig(tol)),
        (None, None) => format!("抵抗 {}", ohms(r.rmin)),
    };
    let tripped = if r.pd.is_some() { format!("、切れているときの電力 {} W", sig(pd)) } else { String::new() };
    let usage = if ceramic {
        "抵抗が数 Ω あるので、小さな電流の線 (センサー・信号線・小さな電源) の保護に。切れると抵抗が大きくなって電流をしぼり、電流を切って冷えると元に戻る"
    } else {
        "電流を切って冷えると元に戻る。USB の 5 V の口・電池・モーターの線の保護などに"
    };
    let description = format!(
        "{maker} {} {what}。{} までは流れ続け、{} 以上で切れる (高い抵抗になる)。{hot}{trip_time}{resist}{tripped}。{usage}。データシート ({maker} {}) の表から作った等価モデル",
        r.part,
        amps(r.hold),
        amps(r.trip),
        s.series
    );
    let at = if ceramic { "25 ℃" } else { "23 ℃" };
    let mut rows = vec![
        json!({"name": "保持電流 Ihold", "value": amps(r.hold), "condition": format!("{at}、切れずに流し続けられる")}),
        json!({"name": "切れる電流 Itrip", "value": amps(r.trip), "condition": at}),
    ];
    for (t, a) in &r.hot {
        rows.push(json!({"name": "保持電流 Ihold", "value": amps(*a), "condition": format!("{} ℃", sig(*t))}));
    }
    if r.hot.is_empty()
        && let Some((t, a)) = hold_hot(s, r)
    {
        rows.push(json!({"name": "保持電流 Ihold", "value": amps(a), "condition": format!("{} ℃ (温度による下がりの表から)", sig(t))}));
    }
    for (t, a) in &r.cold {
        rows.push(json!({"name": "切れる電流 Itrip", "value": amps(*a), "condition": format!("{} ℃", sig(*t))}));
    }
    rows.push(json!({"name": "最大電流 Imax", "value": amps(r.imax), "condition": format!("{} V", sig(r.vmax))}));
    if let Some((i, t)) = r.test {
        rows.push(json!({"name": "切れる時間", "value": format!("{} s 以下", sig(t)), "condition": amps(i)}));
    }
    rows.push(json!({"name": "抵抗", "value": resist.trim_start_matches("抵抗 "), "condition": if r.rmax.is_some() { "最小・切れて戻ったあとの最大" } else { "25 ℃" }}));
    if r.pd.is_some() {
        rows.push(json!({"name": "切れているときの電力", "value": format!("{} W", sig(pd)), "condition": "代表値"}));
    }
    rows.push(json!({"name": "使用温度", "value": format!("{}〜+{} ℃", sig(s.temp.0), sig(s.temp.1))}));
    let mut limits = vec![
        "電源を入れた瞬間 (DC の動作点) は冷えているものとし、熱は時刻 0 から溜まります。".to_string(),
        match r.test {
            Some((i, t)) => format!(
                "熱の溜まり (時定数 {} s) で、保持電流 {} と切れる電流 {} の間で切れるようにした簡易モデルです。{} で {} s (表の最大) に合わせ、ほかの電流の切れる時間は時定数の式からの目安です (データシートの「切れる時間と電流」の図とは少しずれます)。",
                sig(tau), amps(r.hold), amps(r.trip), amps(i), sig(t)
            ),
            None => format!(
                "熱の溜まり (時定数 {} s) で、保持電流 {} と切れる電流 {} の間で切れるようにした簡易モデルです。{}。切れる時間は目安です。",
                sig(tau), amps(r.hold), amps(r.trip), s.trip_note
            ),
        },
        if r.pd.is_some() {
            format!("切れると、電力が {} W 前後になる抵抗 (電圧の 2 乗 ÷ {} W、{} 以上) になります。電流を切る (電圧を外す) と冷えて、元の {} に戻ります。", sig(pd), sig(pd), ohms(floor), ohms(r.rmin))
        } else {
            format!("切れると、電力が切れるときの電力 {} W 前後になる抵抗 (電圧の 2 乗 ÷ {} W) になります (仕様書に切れているときの電力が無いため)。電流を切る (電圧を外す) と冷えて、元の {} に戻ります。", sig(pth), sig(pth), ohms(r.rmin))
        },
    ];
    limits.push(if ceramic {
        "切れる前の抵抗は 25 ℃ の値のまま (実物は温まると少しずつ上がる)。周囲の温度による保持電流の変化 (表の高温の値) は入っていません。".into()
    } else {
        "抵抗は表の最小の値です。周囲の温度による保持電流の変化 (高温で小さくなる) と、何度も切れたあとの抵抗の上がりは入っていません。".into()
    });
    limits.push("最終の確認は、メーカーのデータシートで行ってください。".into());
    let tag = if ceramic { format!("PTC_{}_Murata_{}", s.size.split(' ').next().unwrap_or(""), s.series) } else { format!("Fuse_{}_Bel_{}", s.size.split(' ').next().unwrap_or(""), s.series) };
    let v = json!({
        "name": r.part,
        "category": "保護",
        "description": description,
        "datasheet": s.datasheet,
        "prefix": "F",
        "value": r.part,
        "glyph": "resistor",
        "pins": [{"number": "1", "name": "1", "side": "left"}, {"number": "2", "name": "2", "side": "right"}],
        "package": {"type": "explicit", "pads": [pad("1", -x), pad("2", x)], "holes": []},
        "footprint_name": tag,
        "height": r.height,
        "body": {"shape": "rect", "w": s.body.0, "h": s.body.1, "x": 0.0, "y": 0.0, "mark": "none"},
        "sim": {
            "kind": "subckt",
            "name": sub,
            "text": text,
            "pins": ["1", "2"],
            "limits": limits,
            "origin": {"kind": "equivalent", "source": format!("{} ({} の行)", s.source, r.part)},
        },
        "ratings": {"v_max": r.vmax, "i_max": r.hold, "rows": rows},
    });
    serde_json::from_value(v).map_err(|e| format!("{}: {e}", r.part))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every table reads, every row makes a clean part (valid, pads apart), and the time constants are of a part's size: 1 s
    /// for Murata's chips up to 100 s for Bel's (a 0.1 A part whose trip time is given at 8 A heats far faster than the
    /// single time constant would keep up near its trip current).
    #[test]
    fn every_ptc_row_makes_a_part() {
        let series = Series::bundled();
        assert_eq!(series.len(), BUNDLED.len(), "a table does not read");
        let mut n = 0;
        for s in &series {
            for r in &s.rows {
                let p = make(s, r).unwrap_or_else(|e| panic!("{e}"));
                assert!(!p.has_errors(), "{}: {:?}", r.part, p.validate());
                assert!(p.footprint().unwrap().tight_pads().is_empty(), "{}", r.part);
                let (_, tau, _, _) = heat(s, r).unwrap();
                assert!((0.5..120.0).contains(&tau), "{}: τ = {tau} s", r.part);
                n += 1;
            }
        }
        assert_eq!(n, 127);
        assert_eq!(bundled_parts().len(), 127);
        let names: std::collections::HashSet<&str> = bundled_parts().iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names.len(), 127, "part numbers are not repeated");
    }

    /// Each series is one family whose drum rows all differ (0ZCM0008FF2G and FA2G only by their height), and every part
    /// is a member of its family.
    #[test]
    fn each_series_is_a_family_with_rows_that_read_apart() {
        assert_eq!(families().len(), BUNDLED.len());
        for f in families() {
            let labels: std::collections::HashSet<&str> = f.members.iter().map(|m| m.label.as_str()).collect();
            assert_eq!(labels.len(), f.members.len(), "{}: two rows read the same", f.series);
            assert!(f.members.windows(2).all(|w| w[0].hold <= w[1].hold), "{}", f.series);
            assert!(member(&f.default).is_some(), "{}", f.series);
        }
        for p in bundled_parts() {
            let (f, _) = member(&p.name).unwrap_or_else(|| panic!("{} in no family", p.name));
            assert!(p.name.starts_with(&f.series), "{}", p.name);
        }
        let (_, m) = member("0ZCM0008FA2G").unwrap();
        assert_eq!(m.label, "80 mA 15V 高さ0.6mm");
        let (_, m) = member("PRG18BC1R0MM1RB").unwrap();
        assert_eq!(m.label, "330 mA 6V");
    }

    /// The heat node of MF-MSMF150/24X (Bourns), made by hand before this table, comes out the same from its row.
    #[test]
    fn the_bourns_part_is_what_its_row_would_make() {
        let s = Series { maker: "Bourns".into(), series: "MF-MSMF".into(), kind: "polymer".into(), size: "1812".into(), datasheet: String::new(), source: String::new(), body: (4.6, 3.24), land: (3.1, 1.68, 2.95), temp: (-40.0, 85.0), derate85: vec![], trip_point: None, trip_note: String::new(), rows: vec![] };
        let r = Row { part: "MF-MSMF150/24X".into(), hold: 1.5, trip: 3.0, vmax: 24.0, imax: 20.0, pd: Some(1.0), test: Some((8.0, 1.5)), rmin: 0.03, rmax: Some(0.12), r_tol: None, height: 1.6, hot: vec![], cold: vec![] };
        let (_, text) = model(&s, &r).unwrap();
        let bundled: PartDef = serde_json::from_str(crate::EXAMPLES.iter().find(|e| e.0 == "MF-MSMF150_24X").map(|e| e.1).unwrap()).unwrap();
        let lines = |t: &str| t.lines().filter(|l| l.starts_with("Cx") || l.starts_with("Rl")).map(str::to_string).collect::<Vec<_>>();
        assert_eq!(lines(&text), lines(&bundled.sim.unwrap().text));
    }
}
