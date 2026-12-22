//! 0.1 inch pin headers and sockets, screw terminal blocks and trimmers: the plain parts a shop sells in every count or value, each
//! drawing expanded into one part per number of pins (or per resistance) like `jst.rs`, and shown as one row with a drum (`drumfam`).
//!
//! The drawings (read 2026-12-22): pin headers PH-1xXXSG and PH-2xXXSG (Enn Corp., from Akizuki's product pages), sockets PBS / PBD
//! (YH-PBS(F)/PBD(F)-001A-001), Same Sky's TB007-508 terminal block, Bourns' trimmers 3362P and 3296W. The headers' and sockets' footprints are the
//! built-in ones (`PinHeader_1x5`, `PinSocket_1x5`), so a board's 「ピンソケットに差す」 (`pcb_core::assembly::socket_items`) and a
//! placed socket are the same line of the parts list.
//!
//! The trimmers have a model: two resistors that share the value by the simulation-only pin POS (0 to 1 V = counter-clockwise to
//! clockwise end; the middle when it is left open).

use crate::PartDef;
use crate::drumfam::{Family, Member};
use serde_json::{Value, json};
use std::sync::OnceLock;

/// A header, socket or terminal block: one drawing.
struct Conn {
    maker: &'static str,
    /// The family's name, and the part number with `{n}` / `{nn}` for the pins of a row.
    series: &'static str,
    pattern: &'static str,
    /// What it is, for the row and the description.
    kind: &'static str,
    use_for: &'static str,
    /// The built-in footprint's start ("PinHeader_1x"), or none: the terminal block's own land.
    builtin: Option<&'static str>,
    rows: u32,
    counts: (u32, u32),
    default: u32,
    amps: f64,
    /// The rated voltage, where the drawing gives one (a withstand voltage is not one).
    volts: Option<f64>,
    rating_note: &'static str,
    datasheet: &'static str,
    search: &'static str,
}

const CONNS: [Conn; 5] = [
    Conn {
        maker: "Enn Corp.",
        series: "PH-1x□SG",
        pattern: "PH-1x{nn}SG",
        kind: "ピンヘッダ 1 列 (2.54 mm)",
        use_for: "オスのピン。ジャンパ線 (メス) を差す・基板に差し込む・ジャンパピンで選ぶ所に",
        builtin: Some("PinHeader_1x"),
        rows: 1,
        counts: (2, 40),
        default: 4,
        amps: 3.0,
        volts: None,
        rating_note: "耐電圧の試験は 1000 V (使ってよい電圧ではない)",
        datasheet: "https://akizukidenshi.com/goodsaffix/PH-1xXXSG.pdf",
        search: "ピンヘッダ ヘッダピン オス 2.54 ジャンパ pin header",
    },
    Conn {
        maker: "Enn Corp.",
        series: "PH-2x□SG",
        pattern: "PH-2x{nn}SG",
        kind: "ピンヘッダ 2 列 (2.54 mm)",
        use_for: "オスのピン。フラットケーブル (メス) を差す・拡張の口・ジャンパピンで選ぶ所に。番号は 1・2 / 3・4 … と横に進む",
        builtin: Some("PinHeader_2x"),
        rows: 2,
        counts: (2, 40),
        default: 5,
        amps: 3.0,
        volts: None,
        rating_note: "耐電圧の試験は 600 V (使ってよい電圧ではない)",
        datasheet: "https://akizukidenshi.com/goodsaffix/PH-2xXXSG.pdf",
        search: "ピンヘッダ ヘッダピン オス 2列 2.54 フラットケーブル IDC pin header",
    },
    Conn {
        maker: "YH",
        series: "PBS-2.54-1x□",
        pattern: "PBS-2.54-1x{nn}",
        kind: "ピンソケット 1 列 (2.54 mm)",
        use_for: "メスのソケット (高さ 8.5 mm)。マイコンの基板やモジュールを抜き差しできるように載せる所・ジャンパ線 (オス) を差す所に",
        builtin: Some("PinSocket_1x"),
        rows: 1,
        counts: (2, 40),
        default: 8,
        amps: 3.0,
        volts: Some(250.0),
        rating_note: "交流の実効値",
        datasheet: "https://cdn.shopify.com/s/files/1/0174/1800/files/PBS_F_and_PBD_F.pdf",
        search: "ピンソケット メス ソケット 2.54 Arduino Pico モジュール pin socket female header",
    },
    Conn {
        maker: "YH",
        series: "PBD-2.54-2x□",
        pattern: "PBD-2.54-2x{nn}",
        kind: "ピンソケット 2 列 (2.54 mm)",
        use_for: "メスのソケット (高さ 8.5 mm)。2 列のピンの基板 (Raspberry Pi の 2×20 など) を載せる所に。番号は 1・2 / 3・4 … と横に進む",
        builtin: Some("PinSocket_2x"),
        rows: 2,
        counts: (2, 40),
        default: 20,
        amps: 3.0,
        volts: Some(250.0),
        rating_note: "交流の実効値",
        datasheet: "https://cdn.shopify.com/s/files/1/0174/1800/files/PBS_F_and_PBD_F.pdf",
        search: "ピンソケット メス ソケット 2列 2.54 Raspberry Pi pin socket female header",
    },
    Conn {
        maker: "Same Sky",
        series: "TB007-508",
        pattern: "TB007-508-{nn}BE",
        kind: "ねじ式の端子台 (5.08 mm)",
        use_for: "電線をねじで締めて留める口 (AWG 24〜12、2.5 mm²、むき 7 mm、ねじ M3)。電源の入口・モーター・リレーの出口に",
        builtin: None,
        rows: 1,
        counts: (2, 24),
        default: 2,
        amps: 16.0,
        volts: Some(250.0),
        rating_note: "IEC。UL は 300 V",
        datasheet: "https://www.sameskydevices.com/product/resource/tb007-508.pdf",
        search: "ターミナルブロック 端子台 ねじ 電線 5.08 5.0 スクリュー terminal block",
    },
];

/// The terminal block's drawing: pitch, hole, the body's depth and how far it reaches in front of the pins (the wires' side), height.
const TB: (f64, f64, f64, f64, f64) = (5.08, 1.6, 10.25, 4.9, 14.0);

fn conn(c: &Conn, n: u32) -> Result<PartDef, String> {
    let name = c.pattern.replace("{nn}", &format!("{n:02}"));
    let total = n * c.rows;
    let pins: Vec<Value> = (1..=total).map(|i| json!({"number": i.to_string(), "name": i.to_string(), "side": if c.rows == 2 && i % 2 == 0 { "right" } else { "left" }, "kind": "passive"})).collect();
    let volts = c.volts.map_or(String::new(), |v| format!("・{v} V"));
    let mut v = json!({
        "name": name,
        "category": "コネクタ",
        "datasheet": c.datasheet,
        "prefix": "J",
        "value": name,
        "pins": pins,
        "ratings": {"i_max": c.amps, "v_max": c.volts, "t_max": 105.0, "rows": [
            {"name": "電流 (1 極あたり)", "value": format!("{} A", c.amps)},
            {"name": "電圧", "value": c.volts.map_or("図面に無い".to_string(), |v| format!("{v} V")), "condition": c.rating_note},
            {"name": "使える温度", "value": "−40〜+105 °C"},
        ]},
    });
    let size = match c.builtin {
        Some(start) => {
            let fp = format!("{start}{n}");
            v["package"] = if c.rows == 1 {
                let pads: Vec<Value> = (0..n).map(|i| json!({"pin": (i + 1).to_string(), "x": 0.0, "y": -(i as f64) * 2.54, "shape": if i == 0 { "rect" } else { "circle" }, "w": 1.7, "h": 1.7, "drill": 1.0})).collect();
                json!({"type": "explicit", "pads": pads})
            } else {
                json!({"type": "double_row", "pins": total, "pitch": 2.54, "row_spacing": 2.54, "pad_d": 1.7, "drill": 1.0})
            };
            v["footprint_name"] = json!(fp);
            format!("穴 φ1.0 mm・2.54 mm ピッチ (図面の推奨は φ1.02)、長さ {:.2} mm", n as f64 * 2.54)
        }
        None => {
            let (pitch, drill, depth, front, height) = TB;
            let pads: Vec<Value> = (0..n).map(|i| json!({"pin": (i + 1).to_string(), "x": i as f64 * pitch, "y": 0.0, "shape": if i == 0 { "rect" } else { "circle" }, "w": 2.8, "h": 2.8, "drill": drill})).collect();
            v["package"] = json!({"type": "explicit", "pads": pads});
            v["footprint_name"] = json!(format!("TerminalBlock_TB007-508_1x{n:02}_P5.08mm"));
            v["height"] = json!(height);
            v["body"] = json!({"shape": "rect", "w": n as f64 * pitch, "h": depth, "x": (n - 1) as f64 * pitch / 2.0, "y": depth / 2.0 - front, "mark": "dot", "mark_pin": "1"});
            format!("電線の口は 1 番ピンを左に見て下 (基板の縁に向けて置く)。穴 φ{drill} mm・{pitch} mm ピッチ、長さ {:.2} mm × 奥行き {depth} mm、高さ {height} mm。パッドの外径 φ2.8 は図面に無いので目安", n as f64 * pitch)
        }
    };
    v["description"] = json!(format!("{} {}、{n}{} 極 ({} A{volts})。{}。{size}。シミュレーションモデルなし (つなぎ口)", c.maker, c.kind, if c.rows == 2 { "×2" } else { "" }, c.amps, c.use_for));
    serde_json::from_value(v).map_err(|e| format!("{name}: {e}"))
}

/// A trimmer: one drawing of Bourns.
struct Trim {
    series: &'static str,
    kind: &'static str,
    about: &'static str,
    footprint: &'static str,
    /// Pins 1, 2, 3 (x, y).
    pads: [(f64, f64); 3],
    /// The body: width, depth, centre (x, y), height.
    body: (f64, f64, f64, f64, f64),
    datasheet: &'static str,
    source: &'static str,
}

const TRIMS: [Trim; 2] = [
    Trim {
        series: "3362P",
        kind: "半固定抵抗 (1 回転、上から回す)",
        about: "ドライバで 1 回転 (約 240°) 回して合わせる小さい半固定。明るさ・しきい値・LCD のコントラストの調整に",
        footprint: "Potentiometer_Bourns_3362P",
        // the drawing shows the hollow underside (1 left, 3 right, 2 below): from the top 2 is above
        pads: [(-2.54, 0.0), (0.0, 2.54), (2.54, 0.0)],
        body: (6.6, 6.99, 0.0, -0.035, 4.88),
        datasheet: "https://www.bourns.com/docs/product-datasheets/3362.pdf",
        source: "Bourns 3362 データシート (REV. 03/25)",
    },
    Trim {
        series: "3296W",
        kind: "半固定抵抗 (25 回転、上から回す)",
        about: "ねじを 25 回転させて細かく合わせる半固定。基準電圧・測定器の校正のように、少しずつ合わせたい所に",
        footprint: "Potentiometer_Bourns_3296W",
        pads: [(-2.54, 0.0), (0.0, 0.0), (2.54, 0.0)],
        body: (9.53, 4.83, 0.0, 0.0, 10.03),
        datasheet: "https://www.bourns.com/docs/product-datasheets/3296.pdf",
        source: "Bourns 3296 データシート (REV. 02/26)",
    },
];

/// The standard resistances of both data sheets' tables (Ω) and their codes.
const TRIM_VALUES: [(f64, &str); 18] = [
    (10.0, "100"), (20.0, "200"), (50.0, "500"), (100.0, "101"), (200.0, "201"), (500.0, "501"), (1e3, "102"), (2e3, "202"), (5e3, "502"),
    (10e3, "103"), (20e3, "203"), (25e3, "253"), (50e3, "503"), (100e3, "104"), (200e3, "204"), (500e3, "504"), (1e6, "105"), (2e6, "205"),
];

fn ohms(r: f64) -> String {
    if r >= 1e6 { format!("{} MΩ", r / 1e6) } else if r >= 1e3 { format!("{} kΩ", r / 1e3) } else { format!("{r} Ω") }
}

fn trim(t: &Trim, r: f64, code: &str) -> Result<PartDef, String> {
    let name = format!("{}-1-{code}LF", t.series);
    // "Absolute Minimum Resistance: 1 % or 2 ohms max., whichever is greater": the track's ends never reach 0
    let end = (0.01 * r).max(2.0);
    let v_max = (0.5 * r).sqrt().min(300.0);
    let (w, h, x, y, height) = t.body;
    let pads: Vec<Value> = t.pads.iter().enumerate().map(|(i, (x, y))| json!({"pin": (i + 1).to_string(), "x": x, "y": y, "shape": if i == 0 { "rect" } else { "circle" }, "w": 1.6, "h": 1.6, "drill": 0.8})).collect();
    let text = format!(
        ".subckt {name} ccw w cw pos\n* POS: 0 V = fully counter-clockwise (the wiper at pin 1), 1 V = fully clockwise (at pin 3); left open it is held at 0.5 V, the middle\nVh h 0 0.5\nRh h pos 100k\nBa ccw w I=V(ccw,w)/max({end},{r}*limit(V(pos),0,1))\nBb w cw I=V(w,cw)/max({end},{r}*(1-limit(V(pos),0,1)))\n.ends {name}"
    );
    let v = json!({
        "name": name,
        "category": "可変抵抗",
        "description": format!("Bourns {} {} {}、±10 %、0.5 W。{}。ピン 1 と 3 が両端、2 が動く接点 (ワイパ)。右に回すと 2 が 3 に近づく。シミュレーションでは POS のピン (基板には出ない) に 0〜1 V の電圧源をつなぐと位置が変わり、つながなければ真ん中", t.series, t.kind, ohms(r), t.about),
        "datasheet": t.datasheet,
        "prefix": "RV",
        "value": ohms(r).replace([' ', 'Ω'], ""),
        "footprint_name": t.footprint,
        "height": height,
        "body": {"shape": "rect", "w": w, "h": h, "x": x, "y": y, "mark": "dot", "mark_pin": "1"},
        "pins": [
            {"number": "1", "name": "CCW", "side": "top", "kind": "passive"},
            {"number": "2", "name": "W", "side": "right", "kind": "passive"},
            {"number": "3", "name": "CW", "side": "bottom", "kind": "passive"},
            {"number": "P", "name": "POS", "side": "left", "sim_only": true},
        ],
        "package": {"type": "explicit", "pads": pads},
        "sim": {
            "kind": "subckt",
            "name": name,
            "text": text,
            "pins": ["1", "2", "3", "P"],
            "limits": [
                "位置は、シミュレーション専用のピン POS の電圧 (0 V = 左いっぱい、1 V = 右いっぱい) で決まります。つながなければ真ん中です。",
                format!("端の残りの抵抗は、データシートの最大 (1 % か 2 Ω の大きいほう) の {} にしました。", ohms(end)),
                "扱わないもの: 全体の抵抗の誤差 (±10 %)、接点の抵抗の変動 (最大 1 % か 3 Ω)、温度による変化 (±100 ppm/°C)。",
            ],
            "origin": {"kind": "generic", "source": format!("{} の抵抗の表と端の抵抗だけの動作モデル", t.source)},
        },
        "ratings": {"p_max": 0.5, "v_max": (v_max * 10.0).round() / 10.0, "t_max": 125.0, "derate_from": 70.0, "rows": [
            {"name": "抵抗", "value": format!("{} ±10 %", ohms(r))},
            {"name": "電力", "value": "0.5 W", "condition": "70 °C まで。125 °C で 0 W。両端いっぱいに使ったとき (ワイパが端に近いと、もっと小さい)"},
            {"name": "電圧", "value": format!("{:.1} V", v_max), "condition": "両端の間。0.5 W になる電圧と 300 V の小さいほう"},
            {"name": "温度係数", "value": "±100 ppm/°C"},
        ]},
    });
    serde_json::from_value(v).map_err(|e| format!("{name}: {e}"))
}

/// Every part of the tables (made once).
pub fn bundled_parts() -> &'static [PartDef] {
    static PARTS: OnceLock<Vec<PartDef>> = OnceLock::new();
    PARTS.get_or_init(|| {
        let conns = CONNS.iter().flat_map(|c| (c.counts.0..=c.counts.1).map(move |n| conn(c, n)));
        let trims = TRIMS.iter().flat_map(|t| TRIM_VALUES.iter().map(move |(r, code)| trim(t, *r, code)));
        conns.chain(trims).filter_map(|p| p.map_err(|e| eprintln!("headers: {e}")).ok()).collect()
    })
}

/// The tables as rows of the parts list: a drum of the counts, or of the resistances.
pub fn families() -> Vec<Family> {
    let conns = CONNS.iter().map(|c| {
        let name = |n: u32| c.pattern.replace("{nn}", &format!("{n:02}"));
        let two = if c.rows == 2 { "2×" } else { "" };
        Family {
            maker: c.maker.into(),
            series: c.series.into(),
            kind: c.kind.into(),
            size: format!("{two}{}〜{two}{} 極", c.counts.0, c.counts.1),
            default: name(c.default),
            members: (c.counts.0..=c.counts.1).map(|n| Member { name: name(n), key: n as f64, label: format!("{two}{n} 極") }).collect(),
            drum: "極数 (ピンの数)",
            drum_tip: "つなぐ線の数です。ヘッダとソケットは長いものを買って切って使えます (1×40 が安い)。ホイール・上下のドラッグ・上下の行のクリックで回します",
            range: format!("極数 ({two}{}〜{two}{})", c.counts.0, c.counts.1),
            search: c.search,
        }
    });
    let trims = TRIMS.iter().map(|t| Family {
        maker: "Bourns".into(),
        series: t.series.into(),
        kind: t.kind.into(),
        size: if t.series == "3362P" { "6.6 × 7.0 mm".into() } else { "9.5 × 4.8 mm".into() },
        default: format!("{}-1-103LF", t.series),
        members: TRIM_VALUES.iter().map(|(r, code)| Member { name: format!("{}-1-{code}LF", t.series), key: *r, label: ohms(*r) }).collect(),
        drum: "全体の抵抗",
        drum_tip: "ピン 1 と 3 の間の抵抗です。電圧を分けて使うなら 10 kΩ が定番。小さいほど電流が流れて熱くなり、大きいほど次につなぐ回路の影響を受けます。ホイール・上下のドラッグ・上下の行のクリックで回します",
        range: "抵抗 (10 Ω〜2 MΩ)".into(),
        search: "半固定抵抗 ボリューム 可変抵抗 トリマ ポテンショメータ 調整 GF063P trimmer potentiometer",
    });
    conns.chain(trims).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn part(name: &str) -> &'static PartDef {
        bundled_parts().iter().find(|p| p.name == name).unwrap_or_else(|| panic!("{name} is not bundled"))
    }

    /// Every count and value is a valid part with a footprint, once, and in a family.
    #[test]
    fn every_count_and_value_is_a_valid_part() {
        let total: usize = CONNS.iter().map(|c| (c.counts.1 - c.counts.0 + 1) as usize).sum::<usize>() + TRIMS.len() * TRIM_VALUES.len();
        assert_eq!(bundled_parts().len(), total);
        let mut names = std::collections::HashSet::new();
        for p in bundled_parts() {
            assert!(names.insert(p.name.as_str()), "{} twice", p.name);
            assert!(!p.has_errors(), "{}: {:?}", p.name, p.validate());
            assert!(p.footprint().unwrap().tight_pads().is_empty(), "{}", p.name);
            assert!(crate::drumfam::member(&p.name).is_some(), "{} in no family", p.name);
        }
    }

    /// The headers' pads are the built-in footprint's of the same name (a board may take either), and the block's body is the drawing's.
    #[test]
    fn the_lands_are_the_built_in_ones_and_the_drawings() {
        for (name, fp) in [("PH-1x04SG", "PinHeader_1x4"), ("PH-2x05SG", "PinHeader_2x5"), ("PBS-2.54-1x20", "PinSocket_1x20"), ("PBD-2.54-2x20", "PinSocket_2x20")] {
            let mine = part(name).footprint().unwrap();
            let built = pcb_core::footprints::get(fp).unwrap();
            assert_eq!(mine.name, fp);
            let pads = |f: &pcb_core::footprints::Footprint| f.pads.iter().map(|p| (p.pin.clone(), (p.pos.x * 1e3).round() as i64, (p.pos.y * 1e3).round() as i64, p.drill)).collect::<Vec<_>>();
            assert_eq!(pads(&mine), pads(&built), "{name}");
        }
        let b = part("TB007-508-03BE").body.clone().unwrap();
        assert!((b.w - 15.24).abs() < 1e-9 && (b.h - 10.25).abs() < 1e-9 && (b.y - b.h / 2.0 + 4.9).abs() < 1e-9, "{b:?}");
    }
}
