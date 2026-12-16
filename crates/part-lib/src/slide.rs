//! Slide switches made from a table of the maker's catalog (Nidec Components MFS): one row per part, from the catalog's PC hole
//! layout (where the holes are), outline drawing (the body and the knob) and specifications (ratings, contact and insulation
//! resistance). `make` writes the whole part but its 3D body, which SolidCraft builds from the row's knob with the template
//! `slide` (`pcb_core::shape_script`, `ccad shape slide`) and which the bundled file keeps on its last line.
//!
//! Pads: a hole of 1.3 mm or more gets an oval 2.4 x 1.9 mm along the row (the 1.4 mm holes sit 2.5 mm apart in their column, so a
//! round pad would leave 0.3 mm of copper), 1.05 mm or more a 1.5 mm circle, smaller ones a 1.4 mm circle; pin 1 is marked by a square
//! (with rounded corners where its corner would reach a fixing lug). A fixing lug (`MP`, not wired) gets the hole plus 0.4 mm.

use crate::PartDef;
use serde_json::{json, Value};

const URL: &str = "https://www.nidec-components.com/e/catalog/switch/mfs.pdf";
const SRC: &str = "Nidec Components MFS カタログ (www.nidec-components.com/e/catalog/switch/mfs.pdf)";

/// How hot and how long a soldering iron may touch the pins, by the board they are made for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Board {
    /// Glass epoxy and other resin boards: 270 ℃ for 3 s.
    Resin,
    /// Paper phenol boards: 360 ℃ for 3 s.
    Phenol,
}

/// The knob, for the 3D template `slide`: `w` along the body, `d` across it, `h` out of the body; `x` from the body's middle
/// (the knob rests at one end of its travel); `side` 0 = on top, -2 = out of the -y face (then `z` is its middle's height).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Knob {
    pub w: f64,
    pub d: f64,
    pub h: f64,
    pub x: f64,
    pub z: Option<f64>,
    pub side: i8,
}

/// One part of the catalog.
#[derive(Clone, Debug)]
pub struct Slide {
    pub name: &'static str,
    /// The catalog's page with its drawings.
    pub page: u32,
    /// The day the row was checked against the catalog.
    pub checked: &'static str,
    /// 1, 2 or 4 poles, each with A, COM and B.
    pub poles: u8,
    pub shorting: bool,
    /// The DC rating (V, A) and the catalog's rating as written.
    pub dc: (f64, f64),
    pub rating: &'static str,
    /// The largest contact resistance (mΩ) and the least insulation resistance (MΩ).
    pub ron_mohm: f64,
    pub ins_mohm: f64,
    pub force: &'static str,
    pub life: &'static str,
    pub board: Board,
    /// "準標準品" / "受注生産品", or empty.
    pub note: &'static str,
    /// Pin number and centre (mm, y up, the catalog's top view).
    pub pins: &'static [(&'static str, f64, f64)],
    pub hole: f64,
    pub lugs: &'static [(f64, f64)],
    pub lug_hole: f64,
    /// The copper ring round a lug's hole (0.4 mm; less where a lug sits close to a contact).
    pub lug_ring: f64,
    /// The body: length (x), depth (y), height above the board, and its middle's y.
    pub body: (f64, f64, f64, f64),
    /// The top of the knob above the board.
    pub height: f64,
    pub knob: Knob,
    /// The look in words: vertical or horizontal, sizes, where the knob goes.
    pub look: &'static str,
}

/// Three pins in each of two rows: `top` numbers at y = +row/2, `bottom` at -row/2, x = -pitch, 0, +pitch.
macro_rules! grid {
    ($t1:literal $t2:literal $t3:literal / $b1:literal $b2:literal $b3:literal, $pitch:expr, $row:expr) => {
        &[($t1, -$pitch, $row / 2.0), ($t2, 0.0, $row / 2.0), ($t3, $pitch, $row / 2.0), ($b1, -$pitch, -$row / 2.0), ($b2, 0.0, -$row / 2.0), ($b3, $pitch, -$row / 2.0)]
    };
}

/// Four lugs at the corners of a `dx` x `dy` rectangle.
macro_rules! quad {
    ($dx:expr, $dy:expr) => {
        &[(-$dx / 2.0, $dy / 2.0), ($dx / 2.0, $dy / 2.0), (-$dx / 2.0, -$dy / 2.0), ($dx / 2.0, -$dy / 2.0)]
    };
}

const fn up(w: f64, d: f64, h: f64, x: f64) -> Knob {
    Knob { w, d, h, x, z: None, side: 0 }
}

const fn out(w: f64, d: f64, h: f64, x: f64, z: f64) -> Knob {
    Knob { w, d, h, x, z: Some(z), side: -2 }
}

/// Fields every MFS part shares, for `..MFS`.
const MFS: Slide = Slide {
    name: "",
    page: 0,
    checked: "2026-12-15",
    poles: 2,
    shorting: false,
    dc: (30.0, 0.3),
    rating: "DC30V 0.3A",
    ron_mohm: 20.0,
    ins_mohm: 100.0,
    force: "",
    life: "5,000 回",
    board: Board::Phenol,
    note: "",
    pins: &[],
    hole: 0.95,
    lugs: &[],
    lug_hole: 1.4,
    lug_ring: 0.4,
    body: (0.0, 0.0, 0.0, 0.0),
    height: 0.0,
    knob: up(0.0, 0.0, 0.0, 0.0),
    look: "",
};

/// The bundled MFS parts (two poles: the MFS201N for boards; one pole: MFS101D; four poles: MFS401N).
pub const MFS_PARTS: &[Slide] = &[
    Slide {
        name: "MFS201N-4-Z",
        page: 4,
        dc: (30.0, 1.0),
        rating: "AC125V 1A・DC30V 1A",
        ins_mohm: 300.0,
        force: "1.47〜4.41N",
        pins: grid!("1" "2" "3" / "4" "5" "6", 4.0, 2.5),
        hole: 1.4,
        lugs: &[(-8.25, 0.0), (8.25, 0.0)],
        lug_hole: 2.3,
        body: (17.0, 7.5, 9.0, 0.0),
        height: 17.0,
        knob: up(5.2, 4.0, 8.0, -1.5),
        look: "縦形 (つまみが上)。本体 17 × 7.5 × 高さ 9 mm、つまみ 5.2 × 4 mm が本体から 8 mm 上に出る (動き 3 mm)",
        ..MFS
    },
    Slide {
        name: "MFS201N-9-Z",
        page: 4,
        dc: (30.0, 1.0),
        rating: "AC125V 1A・DC30V 1A",
        ins_mohm: 300.0,
        force: "1.47〜4.41N",
        pins: grid!("1" "2" "3" / "4" "5" "6", 4.0, 2.5),
        hole: 1.4,
        lugs: &[(-8.25, 0.0), (8.25, 0.0)],
        lug_hole: 2.3,
        body: (17.0, 7.5, 9.0, 0.0),
        height: 14.0,
        knob: up(5.2, 4.0, 5.0, -1.5),
        look: "縦形 (つまみが上)。本体 17 × 7.5 × 高さ 9 mm、つまみ 5.2 × 4 mm が本体から 5 mm 上に出る (動き 3 mm)",
        ..MFS
    },
    Slide {
        name: "MFS201N-16-Z",
        page: 4,
        dc: (30.0, 1.0),
        rating: "AC125V 1A・DC30V 1A",
        force: "2.94±1.47N",
        pins: grid!("4" "5" "6" / "1" "2" "3", 4.0, 2.5),
        hole: 1.4,
        lugs: &[(-8.1, 0.0), (8.1, 0.0)],
        lug_hole: 1.8,
        // the back row (4 5 6) is 1.6 mm from the back face: the body's middle 0.9 mm towards the knob
        body: (16.7, 7.5, 9.0, -0.9),
        height: 9.0,
        knob: out(5.0, 4.0, 7.1, -1.5, 5.0),
        look: "横形 (つまみが基板と平行に、ピン 1・2・3 の側へ 7.1 mm 出る)。本体 16.7 × 7.5 × 高さ 9 mm、つまみ 5 × 厚さ 4 mm (中心は基板から 5 mm、動き 3 mm)。基板の縁に置いて、つまみを縁の外へ出す",
        ..MFS
    },
    Slide {
        name: "MFS201N-19-Z",
        page: 5,
        shorting: true,
        force: "2.45±0.98N",
        pins: grid!("1" "2" "3" / "4" "5" "6", 2.0, 2.2),
        lugs: quad!(11.0, 5.3),
        body: (11.8, 5.8, 5.4, 0.0),
        height: 7.9,
        knob: up(2.0, 2.0, 2.5, -1.0),
        look: "縦形 (つまみが上)。本体 11.8 × 5.8 × 高さ 5.4 mm、つまみ 2 × 2 mm が本体から 2.5 mm 上に出る (動き 2 mm)",
        ..MFS
    },
    Slide {
        name: "MFS201N-20-Z",
        page: 5,
        shorting: true,
        force: "4.41±1.47N",
        pins: grid!("1" "2" "3" / "4" "5" "6", 2.0, 2.5),
        lugs: quad!(10.2, 7.1),
        body: (11.0, 7.5, 4.0, 0.0),
        height: 6.5,
        knob: up(2.0, 2.0, 2.5, -1.0),
        look: "縦形 (つまみが上)。本体 11 × 7.5 × 高さ 4 mm、つまみ 2 × 2 mm が本体から 2.5 mm 上に出る (動き 2 mm)。受注生産品",
        ..MFS
    },
    Slide {
        name: "MFS201N-21-Z",
        page: 5,
        force: "2.45±0.98N",
        pins: grid!("1" "2" "3" / "4" "5" "6", 2.5, 2.2),
        lugs: &[(-4.25, 0.0), (4.25, 0.0)],
        // the lugs sit 2.1 mm from the outer contacts (hole edges 0.97 mm apart): a thinner ring leaves 0.46 mm of copper
        lug_ring: 0.3,
        body: (9.0, 7.0, 5.0, 0.0),
        height: 7.9,
        knob: up(2.5, 2.0, 2.9, -1.0),
        look: "縦形 (つまみが上)。本体 9 × 7 × 高さ 5 mm、つまみ 2.5 × 2 mm が本体から 2.9 mm 上に出る (動き 2 mm)",
        ..MFS
    },
    Slide {
        name: "MFS201N-23-Z",
        page: 6,
        force: "3.92±2.45N",
        pins: &[("1", -5.0, 0.0), ("2", -3.0, 0.0), ("3", -1.0, 0.0), ("4", 1.0, 0.0), ("5", 3.0, 0.0), ("6", 5.0, 0.0)],
        lugs: quad!(13.3, 3.2),
        body: (14.0, 3.5, 4.0, 0.0),
        height: 4.0,
        knob: out(2.0, 1.5, 2.5, -1.0, 2.5),
        look: "横形 (つまみが基板と平行に 2.5 mm 出る)。ピンは 1 列に 6 本 (2 mm 間隔)。本体 14 × 3.5 × 高さ 4 mm、つまみ 2 × 厚さ 1.5 mm (動き 2 mm)。基板の縁に置いて、つまみを縁の外へ出す",
        ..MFS
    },
    Slide {
        name: "MFS201N-24-Z",
        page: 6,
        force: "1.96±0.98N",
        pins: grid!("1" "2" "3" / "4" "5" "6", 2.0, 2.0),
        lugs: quad!(9.5, 4.0),
        body: (9.8, 5.0, 4.0, 0.0),
        height: 4.0,
        knob: out(2.0, 2.0, 1.5, -1.0, 2.4),
        look: "横形 (つまみが基板と平行に、ピン 4・5・6 の側へ 1.5 mm 出る)。本体 9.8 × 5 × 高さ 4 mm、つまみ 2 × 厚さ 2 mm (中心は基板から 2.4 mm、動き 2 mm)。基板の縁に置いて、つまみを縁の外へ出す",
        ..MFS
    },
    Slide {
        name: "MFS101D-6-Z",
        page: 1,
        checked: "2026-12-16",
        poles: 1,
        dc: (10.0, 0.3),
        rating: "DC10V 0.3A",
        force: "0.98〜2.94N",
        board: Board::Resin,
        // (3) (2) (1) from the left at 2 mm; the two fixing pins 8 mm apart, 2.4 mm behind the contacts and under the body
        pins: &[("1", 2.0, -2.4), ("2", 0.0, -2.4), ("3", -2.0, -2.4)],
        hole: 1.1,
        lugs: &[(-4.0, 0.0), (4.0, 0.0)],
        lug_hole: 1.5,
        body: (10.0, 3.0, 5.0, 0.0),
        height: 8.3,
        knob: up(3.0, 1.2, 3.3, -1.25),
        look: "縦形 (つまみが上)。本体 10 × 3 × 高さ 5 mm、つまみ 3 × 1.2 mm が本体から 3.3 mm 上に出る (動き 2.5 mm)。接点の足は本体の前へ曲がって出て、本体の下の固定の足 (2 本) より 2.4 mm 前で基板に入る",
        ..MFS
    },
    Slide {
        name: "MFS101D-8-Z",
        page: 2,
        checked: "2026-12-16",
        poles: 1,
        shorting: true,
        rating: "DC30V 0.3A・AC30V 2A",
        force: "2.45±0.98N",
        life: "5,000 回 (DC30V 0.3A)・100 回 (AC30V 2A)",
        // the fixing legs at the corners of 11 x 5.3; the contacts 1.5, 3.5, 5.5 mm from the left legs and 1.1 mm above the middle
        pins: &[("1", -4.0, 1.1), ("2", -2.0, 1.1), ("3", 0.0, 1.1)],
        lugs: &[(-5.5, 2.65), (5.5, 2.65), (-5.5, -2.65), (5.5, -2.65)],
        body: (11.8, 5.8, 5.4, 0.0),
        height: 7.9,
        knob: up(2.0, 2.0, 2.5, -1.0),
        look: "縦形 (つまみが上)。本体 11.8 × 5.8 × 高さ 5.4 mm、つまみ 2 × 2 mm が本体から 2.5 mm 上に出る (動き 2 mm)。接点は片側に寄っている",
        ..MFS
    },
    Slide {
        name: "MFS101D-9-Z",
        page: 2,
        checked: "2026-12-16",
        poles: 1,
        dc: (12.0, 0.3),
        rating: "DC12V 0.3A",
        force: "0.98〜2.94N (カタログの表記は 0.98±2.94N)",
        board: Board::Resin,
        // 5 holes of 0.9: the fixing pins 8 mm apart on the middle line, (2) 0.75 mm above it, (1) and (3) 4 mm apart 0.75 mm below
        pins: &[("1", -2.0, -0.75), ("2", 0.0, 0.75), ("3", 2.0, -0.75)],
        lugs: &[(-4.0, 0.0), (4.0, 0.0)],
        lug_hole: 0.95,
        body: (10.0, 3.0, 5.0, 0.0),
        height: 8.1,
        knob: up(3.0, 1.2, 3.1, -1.25),
        look: "縦形 (つまみが上)。本体 10 × 3 × 高さ 5 mm、つまみ 3 × 1.2 mm が本体から 3.1 mm 上に出る (動き 2.5 mm)。足は千鳥 (2 番だけ 1.5 mm 奥)",
        ..MFS
    },
    Slide {
        name: "MFS101D-10-Z",
        page: 2,
        checked: "2026-12-16",
        poles: 1,
        force: "2.94±1.96N",
        note: "準標準品",
        // the PC hole layout has no numbers: 1 2 3 from the left
        pins: &[("1", -2.0, 0.0), ("2", 0.0, 0.0), ("3", 2.0, 0.0)],
        hole: 0.85,
        body: (8.8, 3.5, 4.0, 0.0),
        height: 4.0,
        knob: out(2.0, 2.0, 2.0, -1.0, 2.5),
        look: "横形 (つまみが基板と平行に 2 mm 出る)。本体 8.8 × 3.5 × 高さ 4 mm、つまみ 2 × 厚さ 2 mm (中心は基板から 2.5 mm、動き 2 mm)。基板の縁に置いて、つまみを縁の外へ出す。固定の足は無い (ピン 3 本だけ)",
        ..MFS
    },
    Slide {
        name: "MFS401N-2-Z",
        page: 7,
        checked: "2026-12-16",
        poles: 4,
        shorting: true,
        force: "1.57N 以下 (クリック感なし)",
        note: "受注生産品",
        pins: &[
            ("1", -5.0, 1.25),
            ("2", -3.0, 1.25),
            ("3", -1.0, 1.25),
            ("4", 1.0, 1.25),
            ("5", 3.0, 1.25),
            ("6", 5.0, 1.25),
            ("7", -5.0, -1.25),
            ("8", -3.0, -1.25),
            ("9", -1.0, -1.25),
            ("10", 1.0, -1.25),
            ("11", 3.0, -1.25),
            ("12", 5.0, -1.25),
        ],
        hole: 0.8,
        body: (14.0, 6.0, 3.7, 0.0),
        height: 5.7,
        knob: up(2.0, 2.0, 2.0, -1.0),
        look: "縦形 (つまみが上)。本体 14 × 6 × 高さ 3.7 mm、つまみ 2 × 2 mm が本体から 2 mm 上に出る (動き 2 mm)。ピンは 6 本 × 2 列 (2 mm 間隔、列の間 2.5 mm)、固定の足は無い。つまみにクリック感 (止まる手応え) が無い",
        ..MFS
    },
];

fn g(x: f64) -> String {
    let s = format!("{x}");
    s.strip_suffix(".0").map(str::to_string).unwrap_or(s)
}

/// The pins of the symbol in number order: COM n on the left, A n and B n on the right, a place between the poles on the right and
/// two on the left so that each COM sits level with the middle of its A and B.
fn pin_table(poles: u8) -> Vec<Value> {
    if poles == 1 {
        return vec![json!({"number": "1", "name": "A", "side": "right"}), json!({"number": "2", "name": "COM", "side": "left"}), json!({"number": "3", "name": "B", "side": "right"})];
    }
    let mut out = vec![];
    for k in 0..poles as usize {
        let n = |i: usize| (3 * k + i).to_string();
        let gap = |g: u32| if k > 0 { json!(g) } else { Value::Null };
        let pin = |num: String, name: String, side: &str, gap: Value| {
            let mut p = json!({"number": num, "name": name, "side": side});
            if !gap.is_null() {
                p["gap"] = gap;
            }
            p
        };
        out.push(pin(n(1), format!("A{}", k + 1), "right", gap(1)));
        out.push(pin(n(2), format!("COM{}", k + 1), "left", gap(2)));
        out.push(pin(n(3), format!("B{}", k + 1), "right", Value::Null));
    }
    out
}

fn pads(s: &Slide) -> Vec<Value> {
    let mut out = vec![];
    let mut pins: Vec<_> = s.pins.to_vec();
    pins.sort_by_key(|p| p.0.parse::<u32>().unwrap_or(0));
    for (num, x, y) in pins {
        let one = num == "1";
        out.push(if s.hole >= 1.3 {
            json!({"pin": num, "x": x, "y": y, "shape": if one { "rect" } else { "oval" }, "w": 2.4, "h": 1.9, "drill": s.hole})
        } else {
            let w = if s.hole >= 1.05 { 1.5 } else { 1.4 };
            if one {
                json!({"pin": num, "x": x, "y": y, "shape": "roundrect", "w": w, "h": w, "r": 0.4, "drill": s.hole})
            } else {
                json!({"pin": num, "x": x, "y": y, "shape": "circle", "w": w, "drill": s.hole})
            }
        });
    }
    for &(x, y) in s.lugs {
        out.push(json!({"pin": "MP", "x": x, "y": y, "shape": "circle", "w": ((s.lug_hole + s.lug_ring) * 100.0).round() / 100.0, "drill": s.lug_hole}));
    }
    out
}

fn sim(s: &Slide) -> Value {
    let sub = s.name.replace('-', "_");
    let n = s.poles as usize;
    let (nodes, sw): (String, Vec<String>) = if n == 1 {
        ("a com b".into(), vec!["S1 com a pos 0 SWTOA".into(), "S2 com b pos 0 SWTOB".into()])
    } else {
        (
            (1..=n).map(|k| format!("a{k} com{k} b{k}")).collect::<Vec<_>>().join(" "),
            (1..=n).flat_map(|k| [format!("S{} com{k} a{k} pos 0 SWTOA", 2 * k - 1), format!("S{} com{k} b{k} pos 0 SWTOB", 2 * k)]).collect(),
        )
    };
    let lever = if n == 1 { "the lever is" } else { "the levers are" };
    let (ron, ins) = (g(s.ron_mohm / 1000.0), g(s.ins_mohm));
    let mut text = vec![format!(".subckt {sub} {nodes}"), format!("* {lever} at B while Vpos is 1 V (0 V = at A): the live logic view of the schematic flips {} on a click", if n == 1 { "it" } else { "them" })];
    text.extend(sw);
    text.push("Vpos pos 0 0".into());
    text.push(format!(".model SWTOA SW(RON={ron} ROFF={ins}MEG VT=0.5 VW=-0.1)"));
    text.push(format!(".model SWTOB SW(RON={ron} ROFF={ins}MEG VT=0.5 VW=0.1)"));
    text.push(format!(".ends {sub}"));
    let timing = if s.shorting { "ショーティング (切り替えの途中で、COM が A と B の両方に一瞬つながる)" } else { "ノンショーティング (切り替えの途中で、COM がどちらにもつながらない一瞬がある)" };
    let together = if n == 1 { String::new() } else { format!("{n} つの回路は同時に、一度に切り替わります。") };
    json!({
        "kind": "subckt",
        "name": sub,
        "text": text.join("\n"),
        "pins": (1..=3 * n).map(|i| i.to_string()).collect::<Vec<_>>(),
        "limits": [
            format!("つながっている側は接触抵抗の最大値 {}mΩ、もう一方は絶縁抵抗の最小値 {ins}MΩ のスイッチです。{together}", g(s.ron_mohm)),
            format!("実物は{timing}。切り替える瞬間の接点の跳ね (チャタリング) も、このモデルにはありません。"),
            "ふつうの解析 (DC・過渡など) では、A 側につないだまま計算します。",
        ],
        "origin": {"kind": "equivalent", "source": format!("{SRC} の {} ページ (定格・接触抵抗・絶縁抵抗・回路図。{} に確かめた)", s.page, s.checked)},
    })
}

/// The template `slide`'s sizes for the row that the part's body outline does not give (`ccad shape slide part=NAME <these>
/// write`): the body's height and the knob. Its length, depth and place come from the outline (`shape_script::with_body`).
pub fn shape_params(s: &Slide) -> Vec<(&'static str, f64)> {
    let k = s.knob;
    let mut v = vec![("height", s.body.2), ("knob_w", k.w), ("knob_d", k.d), ("knob_h", k.h), ("knob_x", k.x)];
    if let Some(z) = k.z {
        v.push(("knob_z", z));
    }
    v.push(("side", k.side as f64));
    v
}

/// The part of a row, without its 3D body (`model3d`).
pub fn make(s: &Slide) -> Result<PartDef, String> {
    if ![1, 2, 4].contains(&s.poles) {
        return Err(format!("{}: 回路の数は 1・2・4 のどれかにしてください (今は {})", s.name, s.poles));
    }
    if s.pins.len() != 3 * s.poles as usize {
        return Err(format!("{}: ピンは {} 本のはずが {} 本です", s.name, 3 * s.poles, s.pins.len()));
    }
    let n = s.poles;
    let kind = match n {
        1 => "1 回路 2 接点 (SPDT)",
        2 => "2 回路 2 接点 (DPDT)",
        _ => "4 回路 2 接点 (4PDT)",
    };
    let usage = match n {
        1 => "COM を A か B のどちらかにつなぐ: 電源の入り切り、2 つの信号の切り替えなどに使う",
        2 => "2 つの回路 (COM1 と COM2) が一緒に切り替わる: 電源の + と − を両方切る、2 つの信号を同時に切り替える、などに使う",
        _ => "4 つの回路 (COM1〜COM4) が一緒に切り替わる: 4 本の信号をまとめて切り替える、電源の + と − を入れ替えながら別の線も切り替える、などに使う",
    };
    let lugs = if s.lugs.is_empty() { "" } else { "基板に付ける固定の足 (MP) は、どこにもつながないパッドではんだ付けする。" };
    let note = if s.note.is_empty() { String::new() } else { format!("{}。", s.note) };
    let tag = match n {
        1 => "SPDT",
        2 => "DPDT",
        _ => "4PDT",
    };
    let (len, dep, _, by) = s.body;
    let (solder, board) = match s.board {
        Board::Resin => ("手はんだのみ (自動はんだ不可)、270℃ 3 秒以内", "樹脂の基板 (ガラスエポキシなど)"),
        Board::Phenol => ("手はんだのみ (自動はんだ不可)、360℃ 3 秒以内", "フェノール基板"),
    };
    let v = json!({
        "name": s.name,
        "category": "スイッチ",
        "description": format!("日本電産 (Nidec Components) の小形スライドスイッチ MFS シリーズ、{kind}。{note}{}。{usage}。{lugs}回路図の「デジタル回路を動かす」では、クリックで切り替わる。ふつうの解析では A 側", s.look),
        "prefix": "SW",
        "glyph": match n { 1 => "switch_spdt", 2 => "switch_dpdt", _ => "switch_4pdt" },
        "footprint_name": format!("SW_Slide_{tag}_{}", s.name),
        "datasheet": URL,
        "height": s.height,
        "body": {"shape": "rect", "w": len, "h": dep, "x": 0.0, "y": by, "mark": "none"},
        "pins": pin_table(n),
        "package": {"type": "explicit", "pads": pads(s), "holes": []},
        "sim": sim(s),
        "ratings": {
            "v_max": s.dc.0,
            "i_max": s.dc.1,
            "rows": [
                {"name": "定格", "value": s.rating, "condition": "抵抗負荷"},
                {"name": "最小の開閉", "value": "DC5V 10mA", "condition": "抵抗負荷 (これより小さい電流では接点が不安定になることがある)"},
                {"name": "接触抵抗", "value": format!("{}mΩ (最大)", g(s.ron_mohm)), "condition": "初期"},
                {"name": "絶縁抵抗", "value": format!("{}MΩ (最小)", g(s.ins_mohm)), "condition": "DC500V"},
                {"name": "耐電圧", "value": "AC500V 1 分間"},
                {"name": "操作力", "value": s.force},
                {"name": "寿命", "value": s.life},
                {"name": "切り替え方", "value": if s.shorting { "ショーティング" } else { "ノンショーティング" }},
                {"name": "使用温度", "value": "−10〜+70℃"},
                {"name": "はんだ付け", "value": solder, "condition": board},
            ],
        },
    });
    serde_json::from_value(v).map_err(|e| format!("{}: {e}", s.name))
}

/// The part's file text as bundled: pretty JSON, with the 3D body (`model3d`, thousands of numbers) on one line at the end.
pub fn to_text(p: &PartDef) -> String {
    let mut q = p.clone();
    let mesh = q.model3d.take();
    let mut s = serde_json::to_string_pretty(&q).unwrap_or_default();
    if let Some(m) = mesh {
        s.truncate(s.trim_end().trim_end_matches('}').trim_end().len());
        s.push_str(",\n  \"model3d\": ");
        s.push_str(&serde_json::to_string(&m).unwrap_or_default());
        s.push_str("\n}");
    }
    s + "\n"
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bundled(name: &str) -> &'static str {
        crate::EXAMPLES.iter().find(|e| e.0 == name).unwrap_or_else(|| panic!("{name} is not in EXAMPLES")).1
    }

    /// Writes the bundled MFS parts from the table, keeping each file's 3D body (`model3d`):
    /// `cargo test -p part-lib write_bundled_slides -- --ignored`. A new row needs its body first: `ccad shape slide part=NAME
    /// <shape_params> write` on the file this writes.
    #[test]
    #[ignore]
    fn write_bundled_slides() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("examples");
        for s in MFS_PARTS {
            let mut p = make(s).unwrap();
            let path = dir.join(crate::file_name(s.name));
            if let Ok(old) = std::fs::read_to_string(&path) {
                p.model3d = serde_json::from_str::<PartDef>(&old).ok().and_then(|o| o.model3d);
            }
            std::fs::write(&path, to_text(&p)).unwrap();
        }
    }

    /// Every bundled MFS part is what its row makes (with its own 3D body), passes the part checks with no warning (the copper
    /// between pads included), and its 3D body is as tall as the row says.
    #[test]
    fn the_bundled_slides_are_made_from_their_rows() {
        for s in MFS_PARTS {
            let file = bundled(s.name).replace("\r\n", "\n");
            let mut p = make(s).unwrap();
            let kept: PartDef = serde_json::from_str(&file).unwrap();
            let mesh = kept.model3d.clone().unwrap_or_else(|| panic!("{} has no 3D body", s.name));
            p.model3d = Some(mesh.clone());
            assert_eq!(to_text(&p), file, "{}: run write_bundled_slides", s.name);
            // the fixing lugs (MP) are pads off the symbol: that note only
            let issues = p.validate();
            assert!(issues.iter().all(|i| !i.error && i.message.contains("記号のピンにありません")), "{}: {issues:?}", s.name);
            assert!(p.footprint().unwrap().tight_pads().is_empty(), "{}", s.name);
            let top = mesh.vertices.iter().map(|v| v[2] as f64).fold(f64::MIN, f64::max);
            assert!((top - s.height).abs() < 1e-4, "{}: the body reaches {top} mm, the row says {}", s.name, s.height);
        }
    }

    /// The shape's sizes: the row gives the knob, the body outline the rest; the body goes where the row says (MFS201N-16-Z: 0.9 mm
    /// towards the knob; MFS101D-6-Z: over the fixing pins, 1.1 mm behind the middle of the pads' extent).
    #[test]
    fn the_shape_takes_the_knob_from_the_row_and_the_body_from_the_outline() {
        use pcb_core::shape_script::{with_body, Template};
        let dims = |n: &str| {
            let s = MFS_PARTS.iter().find(|s| s.name == n).unwrap();
            let p = make(s).unwrap();
            let given = shape_params(s).into_iter().map(|(k, v)| (k.to_string(), v)).collect();
            with_body(Template::Slide, &given, p.body.as_ref(), &p.footprint().unwrap().pads)
        };
        let d16 = dims("MFS201N-16-Z");
        assert_eq!((d16["length"], d16["depth"], d16["body_x"], d16["body_y"]), (16.7, 7.5, 0.0, -0.9));
        assert_eq!((d16["knob_z"], d16["side"]), (5.0, -2.0));
        assert_eq!(dims("MFS101D-6-Z")["body_y"], 1.1);
        // what is given stays: the outline fills in only what is missing
        let s = &MFS_PARTS[0];
        let p = make(s).unwrap();
        let given = [("length".to_string(), 20.0)].into_iter().collect();
        assert_eq!(with_body(Template::Slide, &given, p.body.as_ref(), &p.footprint().unwrap().pads)["length"], 20.0);
        assert!(!with_body(Template::Tact, &Default::default(), p.body.as_ref(), &p.footprint().unwrap().pads).contains_key("length"));
    }

    /// `ccad shape … write` changes only the body's line of a part file: taken out and put back, the file is as it was; a new body
    /// replaces the old one in place.
    #[test]
    fn writing_a_body_keeps_the_rest_of_the_file() {
        let file = bundled("MFS201N-21-Z").replace("\r\n", "\n");
        let p: PartDef = serde_json::from_str(&file).unwrap();
        let mesh = p.model3d.clone().unwrap();
        let line = file.lines().position(|l| l.starts_with("  \"model3d\": ")).unwrap();
        let mut lines: Vec<&str> = file.lines().collect();
        lines.remove(line);
        let without = lines.join("\n").replacen("\n  }\n}", "\n  }\n}", 1);
        // the field before it loses its trailing comma when the body goes
        let without = {
            let cut = without.trim_end().strip_suffix('}').unwrap().trim_end().trim_end_matches(',').to_string();
            cut + "\n}\n"
        };
        assert_eq!(crate::with_model3d_text(&without, &mesh).unwrap(), file);
        let mut other = mesh.clone();
        other.vertices[0][2] += 1.0;
        let again = crate::with_model3d_text(&file, &other).unwrap();
        let changed: Vec<(&str, &str)> = file.lines().zip(again.lines()).filter(|(a, b)| a != b).collect();
        assert_eq!(changed.len(), 1);
        assert!(changed[0].0.starts_with("  \"model3d\": "));
        assert_eq!(file.lines().count(), again.lines().count());
    }

}
