//! Relays made from the makers' coil tables: `relays/*.relay.json`, one file per series (one contact form, one kind of coil), one
//! row per coil voltage. The parts are made when the library is read and are not files; the parts list shows a series as one row
//! with a drum by the coil voltage (`drumfam.rs`).
//!
//! The model of a relay that falls back is `fit::RelaySpec`'s (a latch with the table's operate and release voltages as its
//! hysteresis). One that stays (latching) is the same latch without the falling back: with two coils (the bundled `TQ2-L2-5V`)
//! each has its own, with one coil the current's direction sets or resets it.

use crate::PartDef;
use crate::drumfam::{Family, Member};
use crate::fit::{self, num::g};
use serde::Deserialize;
use serde_json::{Value, json};

/// What the contacts do when the coil's current stops.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Coil {
    /// They fall back (single side stable).
    Falls,
    /// They stay; the current the other way round resets them (one coil).
    OneLatching,
    /// They stay; a second coil resets them.
    TwoLatching,
}

/// One pin: its number, its name in the symbol, the symbol's side, and the model's port (empty: not connected inside; with a `'` at
/// the end: a second pin of that port).
pub type Pin = (String, String, String, String);

#[derive(Clone, Debug, Deserialize)]
pub struct Series {
    pub maker: String,
    /// The family's name in the parts list ("TQ2", "SRD…SL-C").
    pub series: String,
    /// What it is: "信号用リレー (2 回路)".
    pub kind: String,
    pub size: String,
    pub default: String,
    pub coil: Coil,
    /// The contacts, and whether they only make (no NC).
    pub poles: usize,
    #[serde(default)]
    pub make_only: bool,
    /// The coil works one way round only (a magnet inside).
    #[serde(default)]
    pub polar: bool,
    /// The must-operate (set, reset) and must-release voltages as shares of the rated voltage.
    pub operate: f64,
    #[serde(default)]
    pub release: f64,
    /// The operate (set) and release (reset) times, the table's max (s).
    pub operate_t: f64,
    pub release_t: f64,
    /// The contact's resistance when new, the table's max (Ω).
    pub contact_r: f64,
    /// The contact's ratings in words, and the smallest load it is for.
    pub contact: String,
    pub contact_max: String,
    #[serde(default)]
    pub smallest: String,
    pub temp: [f64; 2],
    pub pins: Vec<Pin>,
    pub package: Value,
    pub footprint: String,
    /// The body (mm): along x, along y, height.
    pub body: [f64; 3],
    /// What to know about the pins, for the description.
    pub note: String,
    pub datasheet: String,
    pub source: String,
    pub checked: String,
    /// Parts with a file of their own on the same drum.
    #[serde(default)]
    pub also: Vec<Member>,
    pub rows: Vec<TableRow>,
}

/// The part number, then the coil's rated voltage (V), its resistance (Ω) and the highest voltage it may have (V).
pub type TableRow = (String, [f64; 3]);

const BUNDLED: &[&str] = &[
    include_str!("../relays/TQ2.relay.json"),
    include_str!("../relays/TQ2-L.relay.json"),
    include_str!("../relays/TQ2-L2.relay.json"),
    include_str!("../relays/G5V-1.relay.json"),
    include_str!("../relays/G5V-2.relay.json"),
    include_str!("../relays/G5V-2-H1.relay.json"),
    include_str!("../relays/G5LE-1.relay.json"),
    include_str!("../relays/G5LE-1A.relay.json"),
    include_str!("../relays/SRD-SL-C.relay.json"),
];

/// The bundled series (`crates/part-lib/relays/`).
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
            let mut members: Vec<Member> = s.rows.iter().map(|(part, [v, r, _])| Member { name: part.clone(), key: *v, label: format!("{} V ({} mA)", g(*v, 4), g(v / r * 1e3, 3)) }).collect();
            members.extend(s.also.iter().cloned());
            members.sort_by(|a, b| a.key.total_cmp(&b.key));
            let range = format!("コイルの電圧 ({}〜{} V)", g(members.first().map_or(0.0, |m| m.key), 4), g(members.last().map_or(0.0, |m| m.key), 4));
            Family {
                maker: s.maker.clone(),
                series: s.series.clone(),
                kind: s.kind.clone(),
                size: s.size.clone(),
                default: s.default.clone(),
                members,
                drum: "コイルの電圧 (電流)",
                drum_tip: "コイルにかける定格の電圧と、かっこ内はそのとき流れる電流。使う電源の電圧に合わせます。マイコンのピンでは電流が足りないので、トランジスタか MOSFET で動かし、コイルと並列に逆向きのダイオードを入れます。ホイール・上下のドラッグ・上下の行のクリックで回します",
                range,
                search: "リレー 継電器 relay コイル 接点 切り替え 入り切り",
            }
        })
        .collect()
}

/// A latching relay's model: `s` and `r` are the coil voltages scaled so that 0.75 is where they act.
fn latching(name: &str, s: &Series, v: f64, r: f64) -> String {
    let op = s.operate * v;
    let (k, ohm) = (g(0.75 / op, 5), g(r, 5));
    let contacts: Vec<String> = (1..=s.poles).map(|n| format!("com{n} set{n} rst{n}")).collect();
    let (ports, coils, senses) = if s.coil == Coil::TwoLatching {
        ("setp setn rstp rstn", format!("Rset setp setn {ohm}\nRrst rstp rstn {ohm}"), format!("Es s 0 setp setn {k}\nEr r 0 rstp rstn {k}"))
    } else {
        ("cp cn", format!("Rc cp cn {ohm}"), format!("Es s 0 cp cn {k}\nEr r 0 cn cp {k}"))
    };
    let mut l = vec![
        format!(".subckt {name} {ports} {}", contacts.join(" ")),
        format!("* the coil: {ohm} ohm"),
        coils,
        format!("* set and reset at {} V on the coil; the contacts move {} ms later and stay when the current stops. It starts reset", g(op, 5), g(s.operate_t * 1e3, 3)),
        senses,
        "Vh hi 0 1".into(),
        format!("Ylat srlatch q qb 0 hi 60 0.75 0 0 0 td={} s r hi 0 0", g(s.operate_t, 4)),
        format!("* the contacts: closed {} ohm, open 1e9 ohm", g(s.contact_r, 4)),
    ];
    for n in 1..=s.poles {
        l.push(format!("S{n}s com{n} set{n} q 0 SWC"));
        l.push(format!("S{n}r com{n} rst{n} qb 0 SWC"));
    }
    l.push(format!(".model SWC SW(RON={} ROFF=1e9 VT=0.5 VW=0.1)", g(s.contact_r, 4)));
    l.push(format!(".ends {name}"));
    l.join("\n")
}

/// The model's text and its notes for a row.
fn model(s: &Series, sub: &str, v: f64, r: f64) -> Result<(String, Vec<String>), String> {
    if s.coil == Coil::Falls {
        let common: fit::Common = serde_json::from_value(json!({"part": sub, "name": sub, "source": s.source})).map_err(|e| e.to_string())?;
        let f = fit::fit(&fit::Spec::Relay(fit::RelaySpec {
            common,
            coil_v: v,
            coil_r: r,
            operate_v: s.operate * v,
            release_v: s.release * v,
            contact_r: Some(s.contact_r),
            operate_t: Some(s.operate_t),
            release_t: Some(s.release_t),
            coil_l: None,
            make_only: s.make_only,
            poles: s.poles,
            polar: s.polar,
        }))?;
        return Ok((f.text, f.limits));
    }
    let (ohm, op, share) = (g(r, 5), g(s.operate * v, 4), g(s.operate * 100.0, 3));
    let how = if s.coil == Coil::TwoLatching {
        format!("セットとリセットのコイルは {ohm} Ω ずつです。どちらかに {op} V (定格の {share} %) より高い電圧をかけると切り替わり")
    } else {
        format!("コイルは {ohm} Ω です。{op} V (定格の {share} %) より高い電圧を + 側から − 側へかけるとセット、逆向きにかけるとリセットになり")
    };
    let notes = vec![
        format!("データシートの表から作った等価モデルです (メーカーのモデルではありません)。{how}、電流を切ってもその状態を保ちます。始めはリセットです。"),
        format!("閉じた接点は {} Ω (新品の接触抵抗の最大)、開いた接点は 1000 MΩ。接点が動くのは、電圧が届いてから {} ms あと (表の最大) です。", g(s.contact_r, 3), g(s.operate_t * 1e3, 3)),
        "切り替わる電圧は表の最大の値で、実物はもっと低い電圧で動くことが多いです。".into(),
        "扱わないもの: 接点のはね、コイルのインダクタンス (データシートに無いので、切ったときの逆起電力は出ない。保護のダイオードは付けます)、抵抗の ±10 % と温度による変化。".into(),
        "最終の確認は、メーカーの公式モデルで行ってください。".into(),
    ];
    Ok((latching(sub, s, v, r), notes))
}

/// The part of a row.
pub fn make(s: &Series, row: &TableRow) -> Result<PartDef, String> {
    let (name, [v, r, vmax]) = row;
    let (v, r, vmax) = (*v, *r, *vmax);
    if !(v > 0.0 && r > 0.0 && vmax >= v && s.operate > s.release) {
        return Err(format!("{name}: コイルの電圧・抵抗と最大の電圧を確かめてください"));
    }
    let sub: String = name.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect();
    let (mut text, limits) = model(s, &sub, v, r)?;
    // the ports in the text's order, each with its pin
    let mut ports: Vec<String> = text.lines().next().unwrap_or_default().split_whitespace().skip(2).map(String::from).collect();
    let pin_of = |port: &str| s.pins.iter().find(|p| p.3 == port).map(|p| p.0.clone()).ok_or_else(|| format!("{name}: 端子 {port} のピンがありません"));
    let mut pins = ports.iter().map(|p| pin_of(p)).collect::<Result<Vec<_>, _>>()?;
    // a second pin of one contact: a port of its own at the end, tied to the first inside
    for p in &s.pins {
        let Some(of) = p.3.strip_suffix('\'') else { continue };
        let twin = format!("{of}x");
        text = text.replacen(&format!("\n.ends {sub}"), &format!("\n* pin {} is the same terminal\nRt{twin} {of} {twin} 1m\n.ends {sub}", p.0), 1);
        ports.push(twin);
        pins.push(p.0.clone());
        let rest = text.split_once('\n').map(|x| x.1.to_string()).unwrap_or_default();
        text = format!(".subckt {sub} {}\n{rest}", ports.join(" "));
    }
    let ma = v / r * 1e3;
    let falls = s.coil == Coil::Falls;
    let stays = match s.coil {
        Coil::Falls => "コイルに電流を流している間だけ切り替わり、切ると戻る",
        Coil::OneLatching => "コイルにパルスを流すと切り替わり、電流を切ってもそのまま。逆向きのパルスで戻す (ラッチ形、1 コイル)",
        Coil::TwoLatching => "セットのコイルにパルスを流すと切り替わり、電流を切ってもそのまま。リセットのコイルで戻す (ラッチ形、2 コイル)",
    };
    let description = format!(
        "{} {name} {}。コイル {} V・{} mA ({} Ω)。{stays}。接点は {}。{}マイコンのピンでは直接動かせないので、トランジスタか MOSFET で動かし、コイルと並列に逆向きのダイオードを入れます。データシート ({}) の表から作った等価モデル ({})",
        s.maker,
        s.kind,
        g(v, 4),
        g(ma, 3),
        g(r, 5),
        s.contact,
        s.note,
        s.source,
        s.checked
    );
    let mut rows = vec![
        json!({"name": "コイルの定格", "value": format!("{} V・{} mA ({} Ω ±10 %、{} mW)", g(v, 4), g(ma, 3), g(r, 5), g(v * ma, 3))}),
        json!({"name": if falls { "動作電圧" } else { "セット・リセットの電圧" }, "value": format!("{} V (最大)", g(s.operate * v, 4)), "condition": format!("定格の {} %", g(s.operate * 100.0, 3))}),
    ];
    if falls {
        rows.push(json!({"name": "復帰電圧", "value": format!("{} V (最小)", g(s.release * v, 4)), "condition": format!("定格の {} %", g(s.release * 100.0, 3))}));
    }
    rows.extend([
        json!({"name": "コイルの最大電圧", "value": format!("{} V", g(vmax, 4))}),
        json!({"name": "接点の定格 (抵抗負荷)", "value": s.contact}),
        json!({"name": "接点の最大", "value": s.contact_max}),
        json!({"name": "接触抵抗", "value": format!("{} mΩ (最大、初期)", g(s.contact_r * 1e3, 3))}),
        json!({"name": if falls { "動作時間・復帰時間" } else { "セット時間・リセット時間" }, "value": format!("{} ms・{} ms (最大)", g(s.operate_t * 1e3, 3), g(s.release_t * 1e3, 3))}),
    ]);
    if !s.smallest.is_empty() {
        rows.push(json!({"name": "最小の負荷", "value": s.smallest}));
    }
    rows.push(json!({"name": "使える温度", "value": format!("{}〜{} ℃", g(s.temp[0], 3).replace('-', "−"), g(s.temp[1], 3))}));
    let symbol: Vec<Value> = s
        .pins
        .iter()
        .map(|(number, pin, side, port)| {
            let mut p = json!({"number": number, "name": pin, "side": side});
            if port.is_empty() {
                p["kind"] = json!("nc");
            }
            p
        })
        .collect();
    let v = json!({
        "name": name,
        "category": "リレー",
        "description": description,
        "datasheet": s.datasheet,
        "prefix": "K",
        "value": name,
        "pins": symbol,
        "package": s.package,
        "footprint_name": s.footprint,
        "height": s.body[2],
        "body": {"shape": "rect", "w": s.body[0], "h": s.body[1], "mark": "dot", "mark_pin": "1"},
        "sim": {"kind": "subckt", "name": sub, "text": text, "pins": pins, "limits": limits, "origin": {"kind": "equivalent", "source": format!("{} ({name} の行)", s.source)}},
        "ratings": {"rows": rows},
    });
    serde_json::from_value(v).map_err(|e| format!("{name}: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every row makes a valid part whose coil takes the series' power, and each pin of the package is one of the symbol's.
    #[test]
    fn every_row_makes_its_part() {
        assert_eq!(bundled().len(), BUNDLED.len());
        for s in bundled() {
            for row in &s.rows {
                let p = make(s, row).unwrap();
                assert!(!p.validate().iter().any(|i| i.error), "{}: {:?}", row.0, p.validate());
                let fp = p.footprint().unwrap();
                assert!(fp.tight_pads().is_empty(), "{}", row.0);
                assert_eq!(fp.pads.len(), p.pins.len(), "{}", row.0);
                // the part number says the coil's voltage
                let digits: Vec<f64> = row.0.split(|c: char| !(c.is_ascii_digit() || c == '.')).filter_map(|x| x.parse().ok()).collect();
                assert!(digits.contains(&row.1[0]), "{}", row.0);
                let mw = row.1[0] * row.1[0] / row.1[1] * 1e3;
                assert!((90.0..600.0).contains(&mw), "{}: {mw} mW", row.0);
            }
        }
    }

    /// Seen from above the pins go round the way the makers' bottom views say: the G5LE's and the SRD's NO is on the side of the coil
    /// pin 2, below; the two-row ones have pins 1, 2 … along the lower row.
    #[test]
    fn the_pins_are_seen_from_above() {
        let at = |name: &str, pin: &str| {
            let p = bundled_parts().iter().find(|p| p.name == name).unwrap_or_else(|| panic!("{name}"));
            let f = p.footprint().unwrap();
            let q = f.pads.iter().find(|q| q.pin == pin).unwrap();
            (q.pos.x, q.pos.y)
        };
        for name in ["G5LE-1-DC5", "SRD-05VDC-SL-C"] {
            assert!(at(name, "1").0 < at(name, "2").0 && at(name, "2").1 < 0.0 && at(name, "3").1 < 0.0 && at(name, "4").1 > 0.0, "{name}");
            assert!((at(name, "3").0 - at(name, "2").0 - 12.2).abs() < 1e-9 && (at(name, "5").1 - at(name, "2").1 - 12.0).abs() < 1e-9, "{name}");
        }
        assert!(at("G5V-1-DC5", "5").1 < 0.0 && at("G5V-1-DC5", "10").1 > 0.0 && at("G5V-1-DC5", "10").0 < at("G5V-1-DC5", "9").0);
        assert!(at("G5V-2-DC5", "8").1 < 0.0 && at("G5V-2-DC5", "16").1 > 0.0 && at("G5V-2-DC5", "9").0 > at("G5V-2-DC5", "16").0);
    }
}
