//! The plain parts of a shop's bestseller list that hold, switch or plug something: IC sockets, box headers and DIP switches (one
//! drawing expanded per number of pins, shown as one row with a drum like `headers.rs`), and single ones: a panel potentiometer on
//! the board, DC jacks, an earphone jack, a 16×2 character LCD, piezo sounders and battery holders.
//!
//! The drawings (read 2026-12-30, from Akizuki's product pages): Neltron 2227MC, Useconn BH-XXSG, Enn BH-XXRG, ECE EDS, Supertech
//! JH16K6B, Marushin MJ-179PH / MJ-180PH and MJ-8435, Sunlike SC1602B, Murata PKM22EPPH4001-B0 and PKM13EPYH4000-A0, Comfortable
//! BH-321-2P24, CH25-2032LF and CH29-2032LF. Every land here is as seen from above the board; a drawing whose hole layout is the
//! solder side's (MJ-179PH: its side terminal is on the other side in the outline drawings) is turned over. Pad diameters are not
//! in the drawings: hole + 0.8 to 1.2 mm.

use crate::PartDef;
use crate::drumfam::{Family, Member};
use serde_json::{Value, json};
use std::sync::OnceLock;

/// The pages the drawings are on.
const AKI: &str = "https://akizukidenshi.com/goodsaffix/";

/// The IC sockets: pins and the distance of the rows (mm) with the maker's code of it.
const SOCKETS: [(u32, f64, &str); 16] = [
    (6, 7.62, "03"), (8, 7.62, "03"), (14, 7.62, "03"), (16, 7.62, "03"), (18, 7.62, "03"), (20, 7.62, "03"), (24, 7.62, "03"), (28, 7.62, "03"),
    (22, 10.16, "04"), (24, 15.24, "06"), (28, 15.24, "06"), (32, 15.24, "06"), (40, 15.24, "06"), (42, 15.24, "06"), (48, 15.24, "06"), (64, 22.86, "09"),
];

/// The box headers' numbers of pins (both rows together).
const BOX_PINS: [u32; 17] = [6, 8, 10, 12, 14, 16, 20, 24, 26, 30, 34, 40, 42, 44, 50, 60, 64];

/// The DIP switches: positions and the body's length (mm). (The 1-position one has another height; its size "may vary".)
const DIPS: [(u32, f64); 10] = [(2, 6.7), (3, 9.2), (4, 11.7), (5, 14.2), (6, 16.7), (7, 19.2), (8, 21.7), (9, 24.2), (10, 26.7), (12, 31.8)];

fn r2(v: f64) -> f64 {
    (v * 1e4).round() / 1e4
}

fn round_pad(pin: &str, x: f64, y: f64, d: f64, drill: f64, first: bool) -> Value {
    json!({"pin": pin, "x": r2(x), "y": r2(y), "shape": if first { "rect" } else { "circle" }, "w": d, "h": d, "drill": drill})
}

/// The pads of a DIP of `n` pins with the rows `row` apart, pin 1 at the top left, counter-clockwise; the origin in the middle.
fn dip_pads(n: u32, row: f64, d: f64, drill: f64) -> Vec<Value> {
    let half = n / 2;
    let top = (half - 1) as f64 * 1.27;
    (1..=n)
        .map(|i| {
            let (x, y) = if i <= half { (-row / 2.0, top - (i - 1) as f64 * 2.54) } else { (row / 2.0, top - (n - i) as f64 * 2.54) };
            round_pad(&i.to_string(), x, y, d, drill, i == 1)
        })
        .collect()
}

fn socket_name(n: u32, code: &str) -> String {
    format!("2227MC-{n:02}-{code}")
}

fn socket(n: u32, row: f64, code: &str) -> Value {
    let name = socket_name(n, code);
    let half = n / 2;
    // the symbol as the IC's own box: 1 … n/2 down the left, n … n/2 + 1 down the right
    let pins: Vec<Value> = (1..=half).map(|i| (i, "left")).chain((half + 1..=n).rev().map(|i| (i, "right"))).map(|(i, side)| json!({"number": i.to_string(), "name": i.to_string(), "side": side, "kind": "passive"})).collect();
    json!({
        "name": name,
        "category": "コネクタ",
        "description": format!("Neltron 丸ピンの IC ソケット {n} ピン (列の間隔 {row} mm)。IC を抜き差しできるようにする受け口。1 A・100 V。回路図に IC を置くなら、この部品は要りません (IC の穴にソケットの足がそのまま入ります)。モジュールや、中身をあとで決める IC の口として、ソケットだけを置くときに使います。切り欠きのある側の左上が 1 番。穴 φ0.8 mm (図面は φ0.7〜0.9)、高さ 3 mm + IC。シミュレーションモデルなし (つなぎ口)"),
        "datasheet": format!("{AKI}2227MC-XX-XX.pdf"),
        "prefix": "J",
        "value": name,
        "pins": pins,
        "footprint_name": format!("IC_Socket_2227MC-{n:02}-{code}"),
        "height": 4.2,
        "body": {"shape": "rect", "w": r2(row + 2.54), "h": r2(half as f64 * 2.54), "mark": "dot", "mark_pin": "1"},
        "package": {"type": "explicit", "pads": dip_pads(n, row, 1.6, 0.8)},
        "ratings": {"i_max": 1.0, "v_max": 100.0, "t_max": 105.0, "rows": [
            {"name": "電流 (1 ピンあたり)", "value": "1 A"},
            {"name": "電圧", "value": "100 V"},
            {"name": "接触抵抗", "value": "15 mΩ 以下"},
            {"name": "使える温度", "value": "−40〜+105 °C"},
        ]},
    })
}

fn box_name(n: u32, angled: bool) -> String {
    format!("BH-{n:02}{}", if angled { "RG" } else { "SG" })
}

/// A box header: 1 and 2 side by side at the top, the odd pins in the left row (the notch's side). The right-angled one opens to the
/// right: its even row is the one near the body, 2.32 mm from it (4.86 from the odd row).
fn box_header(n: u32, angled: bool) -> Value {
    let name = box_name(n, angled);
    let half = n / 2;
    let pins: Vec<Value> = (1..=n).map(|i| json!({"number": i.to_string(), "name": i.to_string(), "side": if i % 2 == 0 { "right" } else { "left" }, "kind": "passive"})).collect();
    let y = -((half - 1) as f64) * 1.27;
    let len = half as f64 * 2.54 + if angled { 7.6 } else { 7.62 };
    let (maker, file, x, w, height) = if angled { ("Enn Corp.", "BH-XXRG_20240708.pdf", 4.86 + 4.5, 9.0, 8.9) } else { ("Useconn", "BH-XXSG.pdf", 1.27, 8.8, 9.1) };
    let how = if angled { "口は右向き (部品を回して基板の縁に向ける)。1 番は口から遠い列" } else { "切り欠きは左 (1 番のある列の側)" };
    json!({
        "name": name,
        "category": "コネクタ",
        "description": format!("{maker} ボックスヘッダ 2×{half} ピン (2.54 mm{})。フラットケーブル (IDC) のソケットを差す、枠と切り欠きのついたピンヘッダ。切り欠きで逆に差せない。1 極 3 A。番号は 1・2 / 3・4 … と横に進む。{how}。穴 φ1.0 mm、長さ {:.2} mm。シミュレーションモデルなし (つなぎ口)", if angled { "、横向き" } else { "、まっすぐ" }, len),
        "datasheet": format!("{AKI}{file}"),
        "prefix": "J",
        "value": name,
        "pins": pins,
        "footprint_name": format!("BoxHeader_{name}_2x{half:02}_P2.54mm"),
        "height": height,
        "body": {"shape": "rect", "w": w, "h": r2(len), "x": x, "y": r2(y), "mark": "dot", "mark_pin": "1"},
        "package": {"type": "double_row", "pins": n, "pitch": 2.54, "row_spacing": 2.54, "pad_d": 1.7, "drill": 1.0},
        "ratings": {"i_max": 3.0, "t_max": 105.0, "rows": [
            {"name": "電流 (1 極あたり)", "value": "3 A"},
            {"name": "電圧", "value": "図面に無い", "condition": "耐電圧の試験は 1000 V (使ってよい電圧ではない)"},
            {"name": "接触抵抗", "value": "20 mΩ 以下"},
            {"name": "使える温度", "value": "−40〜+105 °C"},
        ]},
    })
}

fn dip_name(n: u32) -> String {
    format!("EDS1{n:02}SZ")
}

/// A DIP switch: switch k between pins k and 2n + 1 − k. Which are closed: the simulation-only pin SET, the sum of 1, 2, 4 … V.
fn dip_switch(n: u32, len: f64) -> Value {
    let name = dip_name(n);
    let pins: Vec<Value> = (1..=n)
        .map(|i| json!({"number": i.to_string(), "name": i.to_string(), "side": "left", "kind": "passive"}))
        .chain((1..=n).map(|i| json!({"number": (2 * n + 1 - i).to_string(), "name": format!("{i}'"), "side": "right", "kind": "passive"})))
        .chain([json!({"number": "S", "name": "SET", "side": "top", "sim_only": true})])
        .collect();
    let pads: Vec<Value> = (1..=2 * n)
        .map(|i| {
            let (x, y) = if i <= n { ((i - 1) as f64 * 2.54, 0.0) } else { ((2 * n - i) as f64 * 2.54, 7.62) };
            round_pad(&i.to_string(), x, y, 1.6, 0.8, i == 1)
        })
        .collect();
    let nodes: Vec<String> = (1..=n).map(|i| format!("a{i}")).chain((1..=n).map(|i| format!("b{i}"))).collect();
    let mut text = vec![
        format!(".subckt {name} {} set", nodes.join(" ")),
        "* SET: the sum of 1 V (switch 1), 2 V (switch 2), 4 V (switch 3) ... of the closed ones; left open: all open".to_string(),
        "Rs set 0 100k".to_string(),
        format!("Bq q 0 V=floor(limit(V(set),0,{})+0.5)", (1u32 << n) - 1),
    ];
    // bit k of the number: floor(q / 2^k) - 2 floor(q / 2^(k+1)); a quarter keeps the division off the edge
    text.extend((1..=n).map(|i| format!("B{i} a{i} b{i} I=V(a{i},b{i})*if(floor((V(q)+0.25)/{})-2*floor((V(q)+0.25)/{})>0.5,20,1n)", 1u32 << (i - 1), 1u32 << i)));
    text.push(format!(".ends {name}"));
    let sim_pins: Vec<String> = (1..=n).map(|i| i.to_string()).chain((1..=n).map(|i| (2 * n + 1 - i).to_string())).chain(["S".to_string()]).collect();
    json!({
        "name": name,
        "category": "スイッチ",
        "description": format!("ECE DIP スイッチ {n} 回路 (足は DIP の並び、列の間隔 7.62 mm)。小さいスイッチが {n} 個並んだもの。番地や動き方の設定に。番号の印刷が手前、ON が奥で、手前の左が 1 番。k 番のスイッチは、k 番の足と向かいの足の間。足の番号は図面に無いので、DIP の数え方 (手前の左から右へ、奥の右から左へ) にした。開け閉めするとき 24 V・25 mA まで。シミュレーションでは、SET のピン (基板には出ない) の電圧で決まる: 1 番だけ ON なら 1 V、2 番は 2 V、3 番は 4 V … を足した電圧 (1 番と 3 番なら 5 V)。つながなければ全部 OFF"),
        "datasheet": format!("{AKI}EDS%20series.pdf"),
        "prefix": "SW",
        "value": name,
        "pins": pins,
        "footprint_name": format!("SW_DIP_EDS1{n:02}SZ"),
        "height": 6.6,
        "body": {"shape": "rect", "w": len, "h": 9.7, "x": r2((n - 1) as f64 * 1.27), "y": 3.81, "mark": "dot", "mark_pin": "1"},
        "package": {"type": "explicit", "pads": pads},
        "sim": {
            "kind": "subckt", "name": name, "text": text.join("\n"), "pins": sim_pins,
            "limits": [
                "ON の抵抗はデータシートの初めの最大 50 mΩ、OFF は 1 GΩ (表の絶縁抵抗 1000 MΩ 以上) にしました。どのスイッチが ON かは、シミュレーション専用のピン SET の電圧 (1・2・4・8 … V の和) で決まります。",
                "扱わないもの: 接点のはね返り、隣のスイッチとの容量 (最大 5 pF)、使い込んだあとの抵抗 (最大 100 mΩ)。",
            ],
            "origin": {"kind": "generic", "source": "ECE EDG/EDS シリーズ データシートの接触抵抗と絶縁抵抗だけの動作モデル"},
        },
        "ratings": {"i_max": 0.1, "v_max": 24.0, "t_max": 70.0, "rows": [
            {"name": "電流 (流したまま)", "value": "100 mA"},
            {"name": "開け閉めする電流と電圧", "value": "25 mA・24 V DC"},
            {"name": "接触抵抗", "value": "50 mΩ 以下 (初め)"},
            {"name": "寿命", "value": "2000 回"},
            {"name": "使える温度", "value": "−25〜+70 °C"},
        ]},
    })
}

/// A bundled battery model under another name, `cells` of them in series, for a holder with its cells in.
fn cells(of: &str, name: &str, cells: usize, note: &str) -> Value {
    let (_, t) = crate::EXAMPLES.iter().find(|(n, _)| *n == of).expect("a bundled battery");
    let d: Value = serde_json::from_str(t).expect("a bundled part");
    let sim = &d["sim"];
    let inner = sim["text"].as_str().unwrap_or_default();
    let mut limits = vec![json!(note)];
    limits.extend(sim["limits"].as_array().cloned().unwrap_or_default());
    let mut text = format!("{inner}\n.subckt {name} p n\n");
    for k in 1..=cells {
        let node = |j: usize| if j == 0 { "p".to_string() } else if j == cells { "n".to_string() } else { format!("m{j}") };
        text += &format!("X{k} {} {} {of}\n", node(k - 1), node(k));
    }
    text += &format!(".ends {name}");
    json!({"kind": "subckt", "name": name, "text": text, "pins": ["1", "2"], "limits": limits, "origin": sim["origin"]})
}

fn sounder(name: &str, file: &str, pitch: f64, drill: f64, pad: f64, dia: f64, height: f64, nf: f64, temp: (f64, f64), level: &str) -> Value {
    json!({
        "name": name,
        "category": "ブザー",
        "description": format!("村田 圧電サウンダ {name} (直径 {dia} mm、足の間隔 {pitch} mm)。発振回路が入っていないので、マイコンの tone() などで音の高さの方形波を加えて鳴らす (直流では鳴らない)。いちばん大きく鳴るのは 4 kHz。極性なし。±15 V まで。直流の電圧はかけたままにしない (銀が動いて壊れる)。IC の足で直接鳴らすときは 1〜2 kΩ を直列に (叩いたとき電圧が出るため)。シミュレーションでは静電容量 {nf} nF だけを表す (音は出ない)"),
        "datasheet": format!("{AKI}{file}"),
        "prefix": "BZ",
        "value": name,
        "glyph": "buzzer",
        "pins": [{"number": "1", "name": "1", "side": "bottom", "kind": "passive"}, {"number": "2", "name": "2", "side": "bottom", "kind": "passive"}],
        "footprint_name": format!("Buzzer_{name}"),
        "height": height,
        "body": {"shape": "circle", "w": dia},
        "package": {"type": "explicit", "pads": [round_pad("1", -pitch / 2.0, 0.0, pad, drill, false), round_pad("2", pitch / 2.0, 0.0, pad, drill, false)]},
        "sim": {
            "kind": "subckt", "name": name.replace('-', "_"),
            "text": format!(".subckt {0} a b\n* the piezo element's capacitance at 1 kHz\nCp a b {nf}n\nRp a b 100Meg\n.ends {0}", name.replace('-', "_")),
            "pins": ["1", "2"],
            "limits": [
                format!("データシートの静電容量 {nf} nF (1 kHz、±30 %) だけを表します。駆動する側に流れる電流と、直列の抵抗でなまる波形を確かめるためのモデルです。"),
                "扱わないもの: 音、4 kHz あたりの共振、叩いたときに出る電圧。",
            ],
            "origin": {"kind": "generic", "source": "村田のデータシートの静電容量だけの動作モデル"},
        },
        "ratings": {"v_max": 15.0, "t_max": temp.1, "rows": [
            {"name": "加えてよい電圧", "value": "±15 V (30 Vp-p) まで"},
            {"name": "音圧", "value": level},
            {"name": "静電容量", "value": format!("{nf} nF ±30 %"), "condition": "1 kHz"},
            {"name": "使える温度", "value": format!("{}〜+{} °C", temp.0.to_string().replace('-', "−"), temp.1)},
        ]},
    })
}

fn dc_jack(name: &str, centre: f64, plug: &str) -> Value {
    // slots 1 mm wide: J (centre) 3.5, S (spring) 3, B (break contact, at the side) 3 mm long; the jack's mouth 13.7 mm in front of J
    let slot = |pin: &str, x: f64, y: f64, l: f64, v: bool| json!({"pin": pin, "x": x, "y": y, "shape": "oval", "w": if v { 2.0 } else { l + 1.0 }, "h": if v { l + 1.0 } else { 2.0 }, "drill": 1.0, "slot": l, "slot_v": v});
    json!({
        "name": name,
        "category": "コネクタ",
        "description": format!("マル信 DC ジャック {name} (中心ピン φ{centre} mm、{plug})。AC アダプタのプラグを差す電源の口。12 V・4 A。J = 中心のピン、S = 外側のばね、B = プラグを抜くと S につながる切替の接点 (電池との切り替えに。2 A まで)。多くのアダプタは中心が + だが、必ずアダプタの表示で確かめる。口は左向き (部品を回して基板の縁に向ける)。足は平たい板なので長穴。図面の穴の図は、外形図と突き合わせるとはんだ面から見た向きなので、ここでは裏返してある。シミュレーションモデルなし (つなぎ口。電源は電圧源で表す)"),
        "datasheet": format!("{AKI}mj179ph_mj180ph.pdf"),
        "prefix": "J",
        "value": name,
        "pins": [
            {"number": "J", "name": "CENTER", "side": "right", "kind": "passive"},
            {"number": "S", "name": "SLEEVE", "side": "right", "kind": "passive"},
            {"number": "B", "name": "BREAK", "side": "right", "kind": "passive"},
        ],
        "footprint_name": format!("DCJack_Marushin_{name}"),
        "height": 11.0,
        "body": {"shape": "rect", "w": 14.5, "h": 9.0, "x": -6.45, "y": 0.0},
        "package": {"type": "explicit", "pads": [slot("J", 0.0, 0.0, 3.5, true), slot("S", -6.0, 0.0, 3.0, true), slot("B", -2.95, -4.9, 3.0, false)]},
        "ratings": {"i_max": 4.0, "v_max": 12.0, "rows": [
            {"name": "電流と電圧", "value": "DC 12 V・4 A", "condition": "切替の接点 (B) は 2 A"},
            {"name": "接触抵抗", "value": "30 mΩ 以下"},
        ]},
    })
}

fn singles() -> Vec<Value> {
    let mut out = vec![dc_jack("MJ-179PH", 1.95, "2.1 mm のプラグ用"), dc_jack("MJ-180PH", 2.35, "2.5 mm のプラグ用")];
    // the potentiometer: its legs bent back along the shaft, so it stands on its back with the shaft up; the wiper as the trimmers'
    out.push(json!({
        "name": "JH16K6B103L20KC",
        "category": "可変抵抗",
        "description": "Supertech 小型ボリューム 10 kΩ B カーブ (直径 17 mm、軸 φ6 mm のギザギザ・長さ 20 mm)、基板に差すタイプ。音量・明るさ・設定のつまみに。足が後ろへ曲がっていて、背中を基板に付けて軸を上に向けて立てる。ケースのパネルには、軸の穴 φ7.5 mm と、その中心から左 (足を手前に見て) 7.8 mm に回り止めの穴 φ3 mm をあける。1 と 3 が両端、2 が動く接点 (ワイパ)。右に回すと 2 が 3 に近づく。0.125 W。シミュレーションでは POS のピン (基板には出ない) に 0〜1 V の電圧源をつなぐと位置が変わり、つながなければ真ん中",
        "datasheet": format!("{AKI}JH16K6B103L20KC-H13.pdf"),
        "prefix": "RV",
        "value": "10k",
        "footprint_name": "Potentiometer_Supertech_JH16K6_Vertical",
        "height": 29.3,
        "body": {"shape": "circle", "w": 17.0, "x": 0.0, "y": 13.0},
        "pins": [
            {"number": "1", "name": "CCW", "side": "top", "kind": "passive"},
            {"number": "2", "name": "W", "side": "right", "kind": "passive"},
            {"number": "3", "name": "CW", "side": "bottom", "kind": "passive"},
            {"number": "P", "name": "POS", "side": "left", "sim_only": true},
        ],
        "package": {"type": "explicit", "pads": [round_pad("1", -5.0, 0.0, 2.2, 1.2, true), round_pad("2", 0.0, 0.0, 2.2, 1.2, false), round_pad("3", 5.0, 0.0, 2.2, 1.2, false)]},
        "sim": {
            "kind": "subckt", "name": "JH16K6B103L20KC",
            "text": ".subckt JH16K6B103L20KC ccw w cw pos\n* POS: 0 V = fully counter-clockwise (the wiper at pin 1), 1 V = fully clockwise (at pin 3); left open it is held at 0.5 V, the middle\nVh h 0 0.5\nRh h pos 100k\nBa ccw w I=V(ccw,w)/max(10,10000*limit(V(pos),0,1))\nBb w cw I=V(w,cw)/max(10,10000*(1-limit(V(pos),0,1)))\n.ends JH16K6B103L20KC",
            "pins": ["1", "2", "3", "P"],
            "limits": [
                "位置は、シミュレーション専用のピン POS の電圧 (0 V = 左いっぱい、1 V = 右いっぱい) で決まります。つながなければ真ん中です。",
                "端の残りの抵抗は、データシートの最大 10 Ω にしました。",
                "扱わないもの: 全体の抵抗の誤差 (±20 %)、回すときの雑音 (最大 47 mV)、B カーブのまっすぐさのずれ。",
            ],
            "origin": {"kind": "generic", "source": "Supertech JH16K6B103L20KC-H13 データシートの抵抗と端の抵抗だけの動作モデル"},
        },
        "ratings": {"p_max": 0.125, "v_max": 35.4, "t_max": 70.0, "rows": [
            {"name": "抵抗", "value": "10 kΩ ±20 %、B カーブ (回した角度に比例)"},
            {"name": "電力", "value": "0.125 W", "condition": "両端いっぱいに使ったとき (ワイパが端に近いと、もっと小さい)"},
            {"name": "電圧", "value": "35.4 V", "condition": "両端の間。0.125 W になる電圧 (部品としての上限は AC 200 V)"},
            {"name": "回る角度", "value": "300° ±5°"},
            {"name": "寿命", "value": "15,000 回"},
            {"name": "使える温度", "value": "−10〜+70 °C"},
        ]},
    }));
    out.push(json!({
        "name": "MJ-8435",
        "category": "コネクタ",
        "description": "マル信 3.5 mm ステレオミニジャック MJ-8435 (基板に寝かせて差す)。イヤホンや音の線のプラグを差す口。1 = スリーブ (GND)、2 = チップ (左の音)、3 = リング (右の音)。2 番の足は 2 本あり、中でつながっている。口は上向き (部品を回して基板の縁に向ける。筒が本体の 2.5 mm 前に出る)。穴は図面の長穴 1.3 × 1 mm・1.3 × 0.8 mm を、作りやすい丸穴 φ1.3 mm にした。電流と電圧の定格は図面に無い。シミュレーションモデルなし (つなぎ口)",
        "datasheet": format!("{AKI}mj8435.pdf"),
        "prefix": "J",
        "value": "MJ-8435",
        "pins": [
            {"number": "2", "name": "TIP", "side": "left", "kind": "passive"},
            {"number": "3", "name": "RING", "side": "left", "kind": "passive"},
            {"number": "1", "name": "SLEEVE", "side": "left", "kind": "passive"},
        ],
        "footprint_name": "Jack_3.5mm_Marushin_MJ-8435",
        "height": 5.5,
        "body": {"shape": "rect", "w": 6.0, "h": 14.0, "x": 0.0, "y": -4.5},
        "package": {"type": "explicit", "pads": [
            round_pad("2", -2.75, -5.5, 2.1, 1.3, false), round_pad("2", 2.75, -5.5, 2.1, 1.3, false),
            round_pad("1", -2.2, -11.0, 2.1, 1.3, true), round_pad("3", 2.2, -11.0, 2.1, 1.3, false),
        ]},
        "ratings": {"rows": [
            {"name": "接触抵抗", "value": "50 mΩ 以下"},
            {"name": "電流と電圧", "value": "図面に無い", "condition": "耐電圧の試験は AC 500 V・1 分 (使ってよい電圧ではない)"},
        ]},
    }));
    // the LCD: pin 1 at the origin; the two rows run along the module's short left side, the odd pins nearer the glass
    let names = ["VDD", "VSS", "VO", "RS", "R/W", "E", "DB0", "DB1", "DB2", "DB3", "DB4", "DB5", "DB6", "DB7"];
    let mut pads: Vec<Value> = (0..14).map(|i| round_pad(&(i + 1).to_string(), if i % 2 == 0 { 0.0 } else { -2.54 }, (i / 2) as f64 * 2.54, 1.8, 1.0, i == 0)).collect();
    // the backlight's two pairs of holes at the other end, A above K (81 mm from the outer row's line)
    let far = 81.0 - 2.54;
    pads.extend([("A", 12.7), ("A", 10.16), ("K", 5.08), ("K", 2.54)].map(|(p, y)| round_pad(p, far, y, 1.8, 1.0, false)));
    let mut pins: Vec<Value> = names.iter().enumerate().map(|(i, n)| json!({"number": (i + 1).to_string(), "name": n, "side": if i < 6 { "left" } else { "right" }, "kind": if i < 2 { "power_in" } else { "passive" }})).collect();
    pins.extend([json!({"number": "A", "name": "LED+", "side": "top", "kind": "passive"}), json!({"number": "K", "name": "LED-", "side": "bottom", "kind": "passive"})]);
    let holes: Vec<Value> = [(-2.54, -4.38), (-2.54, 19.62), (far, -4.38), (far, 19.62)].iter().map(|(x, y)| json!({"x": x, "y": y, "drill": 2.5})).collect();
    out.push(json!({
        "name": "SC1602BSLB",
        "category": "表示器",
        "description": "Sunlike 16 文字 × 2 行の文字の LCD SC1602BSLB-XA-GB-K (HD44780 と同じ使い方、5 V、85 × 30 mm。1 番が +5 V・2 番が GND で、よくある 16 ピンの LCD と逆)。黄緑のバックライトつき。Arduino の LiquidCrystal で使える。【注意】1 番が VDD (+5 V)、2 番が GND。よくある 1 列 16 ピンの LCD (1 番が GND、2 番が +5 V) と逆なので、つなぎ違えると壊れる。VO は表示の濃さ: VDD − VO が 4.5 V くらいで見える (10 kΩ の半固定の真ん中をつなぎ、両端を +5 V と GND に)。R/W は読まないなら GND。4 本でつなぐなら DB4〜DB7 を使う。バックライトは LED+ と LED- に、直列の抵抗を入れてつなぐ (4.1 V・130 mA。5 V から 130 mA 流すなら約 7 Ω)。ピンは左の端に 2 列 7 本ずつ。基板の上に 2×7 のピンヘッダで載せる形の穴。シミュレーションモデルなし",
        "datasheet": format!("{AKI}SC1602BSLB-XA-GB-K_20181119.pdf"),
        "prefix": "DS",
        "value": "SC1602BSLB",
        "pins": pins,
        "footprint_name": "LCD_Sunlike_SC1602B_85x30mm",
        "height": 12.7,
        "body": {"shape": "rect", "w": 85.0, "h": 30.0, "x": 37.96, "y": 7.62, "mark": "dot", "mark_pin": "1"},
        "package": {"type": "explicit", "pads": pads, "holes": holes},
        "ratings": {"v_max": 7.0, "t_max": 50.0, "rows": [
            {"name": "電源 VDD", "value": "4.5〜5.5 V (最大定格 7 V)"},
            {"name": "電源の電流", "value": "2 mA (代表)、3 mA (最大)", "condition": "バックライトを除く"},
            {"name": "High と見る入力", "value": "VDD の 0.7 倍以上", "condition": "VDD = 5 V なら 3.5 V。3.3 V のマイコンの出力では届かない"},
            {"name": "バックライト", "value": "4.1 V (代表)、4.6 V (最大)", "condition": "130 mA"},
            {"name": "使える温度", "value": "0〜+50 °C"},
        ]},
    }));
    out.push(sounder("PKM22EPPH4001-B0", "PKM22EPPH4001-B0.pdf", 10.0, 1.0, 2.2, 22.0, 8.2, 12.0, (-20.0, 70.0), "87 dB (代表)、75 dB (最小)。±1.5 V・4 kHz の方形波、10 cm"));
    out.push(sounder("PKM13EPYH4000-A0", "murata-piezo-speaker-tape.pdf", 5.0, 0.8, 1.6, 12.6, 6.9, 5.5, (-40.0, 85.0), "70 dB (最小)。3 Vp-p・4 kHz の方形波、10 cm"));
    let holder = |name: &str, file: &str, about: String, pads: Vec<Value>, holes: Vec<Value>, body: Value, height: f64, sim: Value, ratings: Value| {
        json!({
            "name": name, "category": "電池", "description": about, "datasheet": format!("{AKI}{file}"), "prefix": "BT", "value": name,
            "pins": [{"number": "1", "name": "+", "side": "right"}, {"number": "2", "name": "-", "side": "left"}],
            "footprint_name": format!("BatteryHolder_{name}"), "height": height, "body": body,
            "package": {"type": "explicit", "pads": pads, "holes": holes}, "sim": sim, "ratings": ratings,
        })
    };
    let hole = |x: f64, y: f64, d: f64| json!({"x": x, "y": y, "drill": d});
    let contact = |ohm: &str, t: (i32, i32)| json!({"i_max": 3.0, "t_max": t.1, "rows": [
        {"name": "電流", "value": "3 A", "condition": "ホルダーの接点。電池のほうがずっと小さい (CR2032 は数 mA まで)"},
        {"name": "接触抵抗", "value": ohm},
        {"name": "使える温度", "value": format!("−{}〜+{} °C", -t.0, t.1), "condition": "ホルダー"},
    ]});
    out.push(holder(
        "BH-321-2P24",
        "BH%20321-2P24.pdf",
        "COMF 電池ボックス 単3 × 2 本 (直列で 3 V)、基板に差すピンつき (58.8 × 32.8 mm、高さ 15.5 mm)。ピンは右の端に 2 本。ねじ (M3) 用の穴 φ3.5 mm が真ん中に 2 つ。+ と − は、電池を入れる面から見た図の刻印から決めた。シミュレーションでは、単3アルカリ電池 2 本が入っているものとして動く (新品で約 3.1 V)".into(),
        vec![round_pad("1", 27.1, -7.25, 2.2, 1.0, true), round_pad("2", 27.1, 7.25, 2.2, 1.0, false)],
        vec![hole(0.0, 7.5, 3.5), hole(0.0, -7.5, 3.5)],
        json!({"shape": "rect", "w": 58.8, "h": 32.8, "x": -0.1, "y": 0.0, "mark": "plus", "mark_pin": "1"}),
        15.5,
        cells("AA_ALKALINE", "BH_321_2P24", 2, "単3アルカリ電池 (同梱の AA_ALKALINE) を 2 本直列にしたモデルです。電池ボックスの接点の抵抗は図面に無いので入れていません。充電池 (ニッケル水素、1.2 V) を入れると、電圧はこれより低くなります。"),
        json!({"rows": [{"name": "電池", "value": "単3 × 2 本 (直列)"}, {"name": "電流", "value": "図面に無い"}]}),
    ));
    out.push(holder(
        "CH25-2032LF",
        "CH25-2032LF.pdf",
        "COMF コイン電池 CR2032 のホルダー (丸い小型、φ22.8 mm、尾を入れて 27.8 mm、高さ 8.8 mm)。基板に寝かせて差す。+ (電池の広い面) を上にして入れ、上の板ばねが + (尾の側の足)、下の接点が −。位置を決める突起の穴が 3 つ (φ1.6 mm、図面の突起は φ1.5)。シミュレーションでは、CR2032 が入っているものとして動く".into(),
        vec![round_pad("1", 0.0, -14.0, 2.2, 1.0, true), round_pad("2", 0.0, 6.0, 2.2, 1.0, false)],
        vec![hole(-4.4, 8.1, 1.6), hole(-4.4, -8.1, 1.6), hole(9.6, 0.0, 1.6)],
        json!({"shape": "rect", "w": 22.8, "h": 27.8, "x": 0.0, "y": -2.5, "mark": "plus", "mark_pin": "1"}),
        8.8,
        cells("CR2032", "CH25_2032LF", 1, "CR2032 (同梱の部品) が 1 個入っているモデルです。ホルダーの接触抵抗 (12 mΩ) は、電池の内部抵抗よりずっと小さいので入れていません。"),
        contact("12 mΩ", (-40, 105)),
    ));
    out.push(holder(
        "CH29-2032LF",
        "CH29-2032LF.pdf",
        "COMF コイン電池 CR2032 のホルダー (背の低い型、28.4 × 16 mm、高さ 5.5 mm)。基板に寝かせて差し、電池は両側からはさむ。左の 1 本の足が − (電池の下の面)、右の 2 本が + (電池の縁)。穴の図は上から見た図として読んだ (図に向きの記載が無いので、発注の前に実物と原寸の図を重ねて確かめる)。シミュレーションでは、CR2032 が入っているものとして動く".into(),
        vec![round_pad("1", 13.55, 1.27, 2.0, 1.2, false), round_pad("1", 13.55, -1.27, 2.0, 1.2, false), round_pad("2", -13.55, 0.0, 2.2, 1.2, false)],
        vec![],
        json!({"shape": "rect", "w": 28.4, "h": 16.0, "mark": "plus", "mark_pin": "1"}),
        5.5,
        cells("CR2032", "CH29_2032LF", 1, "CR2032 (同梱の部品) が 1 個入っているモデルです。ホルダーの接触抵抗 (30 mΩ) は、電池の内部抵抗よりずっと小さいので入れていません。"),
        contact("30 mΩ", (-55, 85)),
    ));
    out
}

/// Every part of the tables and the single ones (made once).
pub fn bundled_parts() -> &'static [PartDef] {
    static PARTS: OnceLock<Vec<PartDef>> = OnceLock::new();
    PARTS.get_or_init(|| {
        let sockets = SOCKETS.iter().map(|&(n, row, code)| socket(n, row, code));
        let boxes = [false, true].into_iter().flat_map(|a| BOX_PINS.iter().map(move |&n| box_header(n, a)));
        let dips = DIPS.iter().map(|&(n, len)| dip_switch(n, len));
        sockets.chain(boxes).chain(dips).chain(singles()).filter_map(|v| serde_json::from_value::<PartDef>(v).map_err(|e| eprintln!("shop_parts: {e}")).ok()).collect()
    })
}

/// The series with one drum: the sockets, the box headers (straight and right-angled) and the DIP switches.
pub fn families() -> Vec<Family> {
    let mut out = vec![Family {
        maker: "Neltron".into(),
        series: "2227MC".into(),
        kind: "IC ソケット (丸ピン)".into(),
        size: "DIP 6〜64 ピン".into(),
        default: socket_name(8, "03"),
        members: {
            let mut m: Vec<Member> = SOCKETS.iter().map(|&(n, row, code)| Member { name: socket_name(n, code), key: n as f64 + row / 100.0, label: format!("{n} ピン (幅 {row})") }).collect();
            m.sort_by(|a, b| a.key.total_cmp(&b.key));
            m
        },
        drum: "ピンの数",
        drum_tip: "差す IC のピンの数と、2 列の間隔です。24 ピンと 28 ピンは幅の狭い物 (7.62 mm) と広い物 (15.24 mm) があるので、IC の幅に合わせます。ホイール・上下のドラッグ・上下の行のクリックで回します",
        range: "ピンの数 (6〜64)".into(),
        search: "ICソケット 丸ピン DIP ソケット 受け口 IC socket machined pin",
    }];
    for (angled, maker, kind) in [(false, "Useconn", "ボックスヘッダ (まっすぐ)"), (true, "Enn Corp.", "ボックスヘッダ (横向き)")] {
        out.push(Family {
            maker: maker.into(),
            series: if angled { "BH-□RG" } else { "BH-□SG" }.into(),
            kind: kind.into(),
            size: "2×3〜2×32 ピン".into(),
            default: box_name(10, angled),
            members: BOX_PINS.iter().map(|&n| Member { name: box_name(n, angled), key: n as f64, label: format!("{n} ピン (2×{})", n / 2) }).collect(),
            drum: "ピンの数",
            drum_tip: "フラットケーブルの線の数に合わせます。10 ピンと 6 ピンは AVR の書き込み、40 ピンは Raspberry Pi でよく使います。ホイール・上下のドラッグ・上下の行のクリックで回します",
            range: "ピンの数 (6〜64)".into(),
            search: "ボックスヘッダ フラットケーブル IDC リボンケーブル ISP 2.54 box header shrouded",
        });
    }
    out.push(Family {
        maker: "ECE".into(),
        series: "EDS1□SZ".into(),
        kind: "DIP スイッチ".into(),
        size: "列の間隔 7.62 mm".into(),
        default: dip_name(4),
        members: DIPS.iter().map(|&(n, _)| Member { name: dip_name(n), key: n as f64, label: format!("{n} 回路") }).collect(),
        drum: "回路の数",
        drum_tip: "並んだスイッチの数です。4 回路で 16 通り、8 回路で 256 通りの設定ができます。ホイール・上下のドラッグ・上下の行のクリックで回します",
        range: "回路の数 (2〜12)".into(),
        search: "DIPスイッチ ディップスイッチ 設定 アドレス 番地 dip switch",
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn part(name: &str) -> &'static PartDef {
        bundled_parts().iter().find(|p| p.name == name).unwrap_or_else(|| panic!("{name} is not bundled"))
    }

    #[test]
    fn every_part_is_valid_once_and_the_series_are_whole() {
        assert_eq!(bundled_parts().len(), SOCKETS.len() + 2 * BOX_PINS.len() + DIPS.len() + 10);
        let mut names = std::collections::HashSet::new();
        for p in bundled_parts() {
            assert!(names.insert(p.name.as_str()), "{} twice", p.name);
            assert!(!p.has_errors(), "{}: {:?}", p.name, p.validate());
            assert!(p.footprint().unwrap().tight_pads().is_empty(), "{}", p.name);
        }
        assert!(families().iter().flat_map(|f| &f.members).all(|m| names.contains(m.name.as_str())));
    }

    /// The lands against the drawings' own numbers (the distances between holes) and against the bundled footprints of the same kind.
    #[test]
    fn the_lands_are_the_drawings() {
        let at = |name: &str, pin: &str| {
            let f = part(name).footprint().unwrap();
            let p = f.pads.iter().find(|p| p.pin == pin).unwrap_or_else(|| panic!("{name} {pin}"));
            (p.pos.x, p.pos.y)
        };
        let apart = |name: &str, a: &str, b: &str| (at(name, a).0 - at(name, b).0, at(name, a).1 - at(name, b).1);
        let near = |got: (f64, f64), want: (f64, f64)| assert!((got.0 - want.0).abs() < 1e-6 && (got.1 - want.1).abs() < 1e-6, "{got:?} for {want:?}");
        // a socket of 28 pins, 0.6 inch: 33.02 along a row, 15.24 across; as the DIP's own holes
        near(apart("2227MC-28-06", "1", "14"), (0.0, 33.02));
        near(apart("2227MC-28-06", "28", "1"), (15.24, 0.0));
        let (_, t) = crate::EXAMPLES.iter().find(|(n, _)| *n == "NJM4558_DIP-8").unwrap();
        let dip = serde_json::from_str::<PartDef>(t).unwrap().footprint().unwrap();
        let d = |p: &str| dip.pads.iter().find(|q| q.pin == p).unwrap().pos;
        near(apart("2227MC-08-03", "5", "1"), (d("5").x - d("1").x, d("5").y - d("1").y));
        // box headers as a 2-row pin header; the DIP switch's rows 7.62 apart, switch 1 between pins 1 and 8
        near(apart("BH-10RG", "9", "2"), (-2.54, -10.16));
        near(apart("EDS104SZ", "8", "1"), (0.0, 7.62));
        // the DC jack: the spring 6 mm in front of the centre's terminal, the break contact at the right of who looks into the mouth
        near(apart("MJ-179PH", "J", "S"), (6.0, 0.0));
        near(apart("MJ-179PH", "B", "J"), (-2.95, -4.9));
        // the LCD: 1 (VDD) and 2 (VSS) side by side, 13 six steps on, the backlight 81 mm from the outer row
        near(apart("SC1602BSLB", "1", "2"), (2.54, 0.0));
        near(apart("SC1602BSLB", "14", "2"), (0.0, 15.24));
        near(apart("SC1602BSLB", "A", "14"), (81.0, -2.54));
        // holders and sounders
        near(apart("BH-321-2P24", "2", "1"), (0.0, 14.5));
        near(apart("CH25-2032LF", "2", "1"), (0.0, 20.0));
        near(apart("PKM22EPPH4001-B0", "2", "1"), (10.0, 0.0));
        near(apart("JH16K6B103L20KC", "3", "1"), (10.0, 0.0));
    }
}
