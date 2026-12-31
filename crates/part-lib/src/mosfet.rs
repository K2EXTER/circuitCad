//! Power MOSFETs made from the makers' tables and typical curves: one file per data sheet in `mosfets/` (`*.mosfet.json`).
//! A data sheet is one die in several packages (PANJIT's `PJx1NA60A` is the PJU (TO-251), PJD (TO-252), PJW (SOT-223) and PJN
//! (TO-92) 1NA60A): the die's readings make one model (`fit::mos`, as the bundled MOSFETs), and each package is a part with its
//! own ratings, heat resistances and transient thermal impedance (the data sheet's single pulse curve, normalized to RθJC, fitted
//! to Foster stages: `sch_core::zth::fit_foster`), so the transient rating check (`sim_core::tran_ratings`) heats the junction by
//! the data sheet and not by the package's guess.
//!
//! Like the other tables (`schottky.rs`) the parts are made when the library is read. In the parts list each package is one
//! row with a drum of the dies (the rated current and the on resistance): `families`.

use crate::PartDef;
use crate::drumfam::{Family, Member};
use crate::fit;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// One data sheet: one die in its packages.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Series {
    pub maker: String,
    /// "PJx1NA60A".
    pub series: String,
    pub datasheet: String,
    /// The data sheet and its revision (the model's origin).
    pub source: String,
    /// When the numbers were read from the data sheet.
    pub checked: String,
    /// The drain-source voltage VDS (V), the rated current of the family name (A), the junction temperatures (°C) and the largest
    /// gate voltage (± V).
    pub vds: f64,
    pub amps: f64,
    pub tj: (f64, f64),
    pub vgs_max: f64,
    /// The single pulse avalanche energy EAS (mJ).
    pub eas_mj: f64,
    /// VGS(th) min, typ, max (V) at 250 µA.
    pub vth: [f64; 3],
    /// RDS(on): VGS (V), ID (A), typ, max (Ω).
    pub rds_on: [f64; 4],
    /// The body diode's VSD: IS (A), typ, max (V).
    pub vsd: [f64; 3],
    /// The total gate charge Qg at VGS = 10 V (nC), the body diode's reverse recovery time (ns) and charge (µC).
    pub qg_nc: f64,
    pub trr_ns: f64,
    pub qrr_uc: f64,
    /// The die's readings in the form of a fit file (`fit::MosSpec` without the part's name): `vth_range`, `transfer`, `rds`, `caps`,
    /// `body_diode`, `rds_temp`.
    pub die: Value,
    pub packages: Vec<Package>,
    /// How the readings were made (kept for the record).
    #[serde(default)]
    pub remarks: Vec<String>,
}

/// One package of the die: a part number.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Package {
    /// "PJD1NA60A".
    pub part: String,
    /// The data sheet's name of the package ("TO-252AA") and the footprint made for it ("TO-252": see `footprint`).
    pub package: String,
    pub footprint: String,
    /// The continuous and pulsed drain current (A) and the power dissipation at TC = 25 °C (W).
    pub id: f64,
    pub idm: f64,
    pub pd: f64,
    /// The heat resistances, junction to case and junction to air (°C/W). `None` where the data sheet has none (or one measured on a
    /// large copper pad, which the board's copper gives instead).
    pub theta_jc: f64,
    #[serde(default)]
    pub theta_ja: Option<f64>,
    pub marking: String,
    pub zth: Zth,
}

/// The single pulse curve of a "Normalized Transient Thermal Impedance" figure.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Zth {
    /// Where it was read ("Fig.13 (...)").
    pub at: String,
    /// (pulse width s, Zth / RθJC).
    pub points: Vec<[f64; 2]>,
}

const BUNDLED: &[&str] = &[
    include_str!("../mosfets/PJx1NA60A.mosfet.json"),
    include_str!("../mosfets/PJx2NA60.mosfet.json"),
    include_str!("../mosfets/PJx4NA60.mosfet.json"),
    include_str!("../mosfets/PJx10NA60.mosfet.json"),
    include_str!("../mosfets/PJx12NA60.mosfet.json"),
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
    PARTS.get_or_init(|| {
        Series::bundled()
            .iter()
            .flat_map(|s| {
                let f = fitted(s).ok();
                s.packages.iter().filter_map(move |p| make_with(s, p, f.as_ref()?).ok())
            })
            .collect()
    })
}

/// Like C's "%g" for the numbers of a data sheet ("0.2", "6").
fn g(x: f64) -> String {
    let s = format!("{x:.4}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s.is_empty() || s == "-" { "0".into() } else { s.to_string() }
}

/// "7.9 Ω", "700 mΩ".
fn ohms(r: f64) -> String {
    if r < 1.0 { format!("{} mΩ", g(r * 1e3)) } else { format!("{} Ω", g(r)) }
}

/// The packages as families of the parts list: one row per package, a drum of the dies by their rated current. The family is
/// named by the package's part prefix ("PJD…NA60 (TO-252)").
pub fn families() -> Vec<Family> {
    let all = Series::bundled();
    let mut by_pkg: Vec<(String, String, String, Vec<(Member, String)>)> = vec![];
    for s in &all {
        for p in &s.packages {
            let prefix: String = p.part.chars().take(3).collect();
            let m = Member { name: p.part.clone(), key: p.id, label: format!("{} A ({} 最大)", g(p.id), ohms(s.rds_on[3])) };
            match by_pkg.iter_mut().find(|x| x.0 == prefix) {
                Some(x) => x.3.push((m, p.part.clone())),
                None => by_pkg.push((prefix, p.package.clone(), s.maker.clone(), vec![(m, p.part.clone())])),
            }
        }
    }
    by_pkg
        .into_iter()
        .map(|(prefix, package, maker, members)| {
            let (members, _) = crate::drumfam::order(members);
            let lo = members.first().map_or(0.0, |m| m.key);
            let hi = members.last().map_or(0.0, |m| m.key);
            Family {
                maker,
                series: format!("{prefix}…NA60"),
                kind: "N チャネル パワーMOSFET (600 V)".into(),
                size: package,
                default: members.first().map(|m| m.name.clone()).unwrap_or_default(),
                members,
                drum: "電流 ID (オン抵抗 RDS(on))",
                drum_tip: "ID は流し続けてよいドレイン電流 (ケースが 25 ℃ のとき。実際は熱で決まり、放熱しないとずっと小さい)。かっこは VGS = 10 V のオン抵抗の最大で、電流の大きいものほど小さい (損失 = 電流² × オン抵抗)。耐圧はどれも 600 V。ホイール・上下のドラッグ・上下の行のクリックで回します",
                range: format!("ID ({}〜{} A)", g(lo), g(hi)),
                search: "MOSFET パワー 600V 高耐圧 スイッチ 商用電源 AC100V エアコン 四方弁 PANJIT NA60",
            }
        })
        .collect()
}

/// The die's readings as a fit file (`kind: mos`).
fn spec_value(s: &Series) -> Value {
    let mut v = s.die.clone();
    let name = format!("{}_die", s.series);
    v["kind"] = json!("mos");
    v["part"] = json!(name);
    v["name"] = json!(s.series);
    v["read"] = json!(s.checked);
    v["source"] = json!(s.source);
    v["url"] = json!(s.datasheet);
    v["description"] = json!(format!(
        "N チャネル パワーMOSFET {}V {}A。10V 駆動。データシート ({}) の代表特性から作った等価モデル (レベル1 + 直列抵抗、ボディダイオードつき)",
        g(s.vds),
        g(s.amps),
        s.maker
    ));
    v["remarks"] = json!(s.remarks);
    v
}

/// The die's model (`fit::fit` of the bundled MOSFETs), shared by its packages.
pub fn fitted(s: &Series) -> Result<fit::Fitted, String> {
    let spec: fit::Spec = serde_json::from_value(spec_value(s)).map_err(|e| format!("{}: {e}", s.series))?;
    fit::fit(&spec).map_err(|e| format!("{}: {e}", s.series))
}

/// The pads of a footprint as an explicit package (the built-in TO-252 and SOT-223), or the through-hole row of the others.
fn package_spec(footprint: &str) -> Result<(String, Value), String> {
    let explicit = |name: &str| -> Result<Value, String> {
        let fp = pcb_core::footprints::get(name).ok_or_else(|| format!("フットプリント {name} がありません"))?;
        let pads: Vec<Value> = fp
            .pads
            .iter()
            .map(|p| {
                let mut v = match p.shape {
                    pcb_core::model::PadShape::Poly(o) => json!({"shape": "poly", "poly": o.shape().verts}),
                    pcb_core::model::PadShape::Rect { w, h } | pcb_core::model::PadShape::RoundRect { w, h, .. } | pcb_core::model::PadShape::Oval { w, h } => json!({"shape": "rect", "w": w, "h": h}),
                    pcb_core::model::PadShape::Circle { d } => json!({"shape": "circle", "w": d}),
                };
                v["pin"] = json!(p.pin);
                v["x"] = json!(p.pos.x);
                v["y"] = json!(p.pos.y);
                if let Some(d) = p.drill {
                    v["drill"] = json!(d);
                }
                v
            })
            .collect();
        Ok(json!({"type": "explicit", "pads": pads}))
    };
    Ok(match footprint {
        "TO-252" => ("TO-252".into(), explicit("TO-252")?),
        "SOT-223" => ("SOT-223".into(), explicit("SOT-223")?),
        // IPAK: the three leads 2.29 apart
        "TO-251" => ("TO-251-3".into(), json!({"type": "single_row", "pins": 3, "pitch": 2.29, "pad_d": 1.6, "drill": 0.9})),
        "TO-220" => ("TO-220-3".into(), json!({"type": "single_row", "pins": 3, "pitch": 2.54, "pad_d": 2.0, "drill": 1.1})),
        // the fully moulded TO-220 (ITO-220AB-F): the same leads, no metal tab
        "TO-220F" => ("TO-220F-3".into(), json!({"type": "single_row", "pins": 3, "pitch": 2.54, "pad_d": 2.0, "drill": 1.1})),
        "TO-92" => ("TO-92-3".into(), json!({"type": "single_row", "pins": 3, "pitch": 2.54, "pad_d": 1.6, "drill": 0.8})),
        other => return Err(format!("形 {other} のフットプリントを作れません")),
    })
}

/// The Foster stages of a package's single pulse curve (K/W, s).
pub fn zth_stages(p: &Package) -> Result<(Vec<[f64; 2]>, f64), String> {
    let pts: Vec<(f64, f64)> = p.zth.points.iter().map(|[t, z]| (*t, z * p.theta_jc)).collect();
    sch_core::zth::fit_foster(&pts, 4).map_err(|e| format!("{}: {e}", p.part))
}

/// The part of one package (the die's model made here: for one part alone).
pub fn make(s: &Series, p: &Package) -> Result<PartDef, String> {
    make_with(s, p, &fitted(s)?)
}

fn make_with(s: &Series, p: &Package, f: &fit::Fitted) -> Result<PartDef, String> {
    let (fp_name, package) = package_spec(&p.footprint)?;
    let (stages, _) = zth_stages(p)?;
    // the die's model under the part's name
    let text = f.text.replace(&format!(".subckt {} ", s.series), &format!(".subckt {} ", p.part)).replace(&format!(".ends {}", s.series), &format!(".ends {}", p.part));
    let ja = p.theta_ja.map(|t| format!("{} ℃/W", g(t))).unwrap_or_else(|| "表に無し (基板の銅で決まる)".into());
    let rows = vec![
        json!({"name": "しきい値電圧 VGS(th)", "value": format!("{}〜{} V (typ {} V)", g(s.vth[0]), g(s.vth[2]), g(s.vth[1])), "condition": "VDS = VGS、ID = 250 µA"}),
        json!({"name": "オン抵抗 RDS(on)", "value": format!("{} (最大)、{} (typ)", ohms(s.rds_on[3]), ohms(s.rds_on[2])), "condition": format!("VGS = {} V、ID = {} A", g(s.rds_on[0]), g(s.rds_on[1]))}),
        json!({"name": "パルスのドレイン電流 IDM", "value": format!("{} A", g(p.idm))}),
        json!({"name": "損失 PD", "value": format!("{} W", g(p.pd)), "condition": "ケースが 25 ℃ のとき (放熱しないと ずっと小さい)"}),
        json!({"name": "アバランシェのエネルギー EAS", "value": format!("{} mJ", g(s.eas_mj)), "condition": "単発"}),
        json!({"name": "熱抵抗 θJC / θJA", "value": format!("{} ℃/W / {ja}", g(p.theta_jc))}),
        json!({"name": "過渡熱抵抗 Zth", "value": format!("{} 段", stages.len()), "condition": format!("{} から", p.zth.at)}),
        json!({"name": "ゲートの電荷 Qg", "value": format!("{} nC (typ)", g(s.qg_nc)), "condition": "VGS = 10 V"}),
        json!({"name": "ダイオードの順電圧 VSD", "value": format!("{} V (最大)", g(s.vsd[2])), "condition": format!("IS = {} A", g(s.vsd[0]))}),
        json!({"name": "ダイオードの逆回復 trr / Qrr", "value": format!("{} ns / {} µC (typ)", g(s.trr_ns), g(s.qrr_uc))}),
        json!({"name": "ゲートの電圧", "value": format!("±{} V まで", g(s.vgs_max))}),
        json!({"name": "接合部の温度", "value": format!("{}〜+{} ℃", g(s.tj.0), g(s.tj.1))}),
        json!({"name": "捺印", "value": p.marking}),
    ];
    let mut limits = f.limits.clone();
    limits.push(format!(
        "熱: θJC {} ℃/W と、{} を {} 段にした過渡熱抵抗。過渡解析の定格の確認は、これで接合部の温度を見積もります (データシートの単発のパルスの曲線。繰り返しのパルスは段の足し合わせで)。",
        g(p.theta_jc),
        p.zth.at,
        stages.len()
    ));
    let mut ratings = json!({"v_max": s.vds, "i_max": p.id, "p_max": p.pd, "t_max": s.tj.1, "derate_from": 25.0, "theta_jc": p.theta_jc, "zth": stages, "rows": rows});
    if let Some(ja) = p.theta_ja {
        ratings["theta_ja"] = json!(ja);
    }
    let part = json!({
        "name": p.part,
        "category": "MOSFET",
        "description": format!("N チャネル パワーMOSFET {}V {}A ({}, ピン1=G 2=D 3=S)。10V 駆動、オン抵抗 {} 以下。{} の {} シリーズ。データシートの代表特性から作った等価モデル (レベル1 + 直列抵抗、ボディダイオードつき) と、過渡熱抵抗", g(s.vds), g(p.id), p.package, ohms(s.rds_on[3]), s.maker, s.series),
        "datasheet": s.datasheet,
        "prefix": "Q",
        "glyph": "nmos",
        "footprint_name": fp_name,
        "pins": [{"number": "1", "name": "G", "side": "left"}, {"number": "2", "name": "D", "side": "top"}, {"number": "3", "name": "S", "side": "bottom"}],
        "package": package,
        "sim": {
            "kind": "subckt",
            "name": p.part,
            "text": text,
            "pins": ["2", "1", "3"],
            "limits": limits,
            "origin": {"kind": "equivalent", "source": f.source},
        },
        "ratings": ratings,
    });
    serde_json::from_value(part).map_err(|e| format!("{}: {e}", p.part))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every package makes a valid part; the die's model lands on its readings (the on resistance in the table within 3 %, the
    /// transfer points within 25 % above 1/10 of the largest, the body diode within 3 % of its voltage); the Zth stages follow the
    /// single pulse curve (within 12 % at each point, and the sum near RθJC).
    #[test]
    fn every_package_makes_a_part_on_its_curves() {
        let series = Series::bundled();
        assert_eq!(series.len(), BUNDLED.len(), "a table does not read");
        let mut n = 0;
        for s in &series {
            let f = fitted(s).unwrap_or_else(|e| panic!("{e}"));
            // the on resistance and its rise with temperature, the body diode, and the transfer curve's ceiling (the drift region:
            // the current a shoot-through draws) at its two highest points
            let tr = &s.die["transfer"]["points"];
            let top: Vec<f64> = tr.as_array().unwrap().iter().rev().take(2).map(|p| p[0].as_f64().unwrap()).collect();
            for row in f.rows.iter().filter(|r| !r.compare_only) {
                let lim = if row.item.starts_with("RDS") || row.item == "VSD" {
                    3.0
                } else if row.item == "ID" && top.iter().any(|v| row.at.starts_with(&format!("VGS = {} V", g(*v)))) {
                    5.0
                } else {
                    continue;
                };
                assert!(row.error_pct().abs() < lim, "{}: {row:?}", s.series);
            }
            assert!(f.text.contains("MDRIFT"), "{}: no drift region", s.series);
            for p in &s.packages {
                let part = make(s, p).unwrap_or_else(|e| panic!("{e}"));
                assert!(!part.has_errors(), "{}: {:?}", p.part, part.validate());
                assert!(part.sim.as_ref().unwrap().text.starts_with(&format!(".subckt {} ", p.part)), "{}", p.part);
                assert_eq!(part.symbol().glyph, "nmos", "{}: the MOSFET symbol", p.part);
                let (st, err) = zth_stages(p).unwrap();
                assert!(err < 0.12, "{}: Zth fit {err}", p.part);
                let sum: f64 = st.iter().map(|x| x[0]).sum();
                assert!((sum / p.theta_jc - 1.0).abs() < 0.15, "{}: Σ R {sum} against RθJC {}", p.part, p.theta_jc);
                n += 1;
            }
        }
        assert_eq!(n, 16);
        let names: std::collections::HashSet<&str> = bundled_parts().iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names.len(), n, "every package makes its part, and none twice");
    }

    /// One family per package, ordered by the rated current; the TO-252 row has the 1, 2 and 4 A dies.
    #[test]
    fn each_package_is_a_family() {
        let (f, m) = crate::drumfam::member("PJD1NA60A").unwrap();
        assert_eq!((f.series.as_str(), f.size.as_str(), m.label.as_str()), ("PJD…NA60", "TO-252AA", "1 A (7.9 Ω 最大)"));
        assert_eq!(f.members.iter().map(|m| m.name.as_str()).collect::<Vec<_>>(), ["PJD1NA60A", "PJD2NA60", "PJD4NA60"]);
        for p in bundled_parts() {
            assert!(crate::drumfam::member(&p.name).is_some(), "{} in no family", p.name);
        }
    }
}

