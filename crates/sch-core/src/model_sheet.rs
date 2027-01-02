//! A part's model drawn as a circuit (候補 Q32): the equivalent circuit on a sheet of its own, with a port for each pin of the part, made
//! into a `.subckt`. The parts of the drawing are the ordinary ones (resistors, sources, library parts with a model) and the elements
//! only a model has (`ELEMENTS`): a source given by an expression, a switch moved by a voltage, a transformer, a diode by its
//! parameters. A value may name a figure in braces (`{VF}`): it becomes a parameter of the subcircuit.

use crate::netlist::net_at;
use crate::symbol_art::{ArtShape, SymArt};
use crate::{extract, CustomSymbol, Kind, Label, PinSide, Schematic, SymPin};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};

/// The drawing kept with the part, to go on with it later.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ModelSheet {
    pub sch: Schematic,
    /// The figures of its own, one a line (`RON = 0.05`); they go before the data sheet's of the same name.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub values: String,
    /// The drawing is of one unit of a part of several (a dual op amp's channel A, with the pins all the units share).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub unit: bool,
}

/// An element only a model has.
pub struct Element {
    /// The name of its symbol, by which it is known in a drawing.
    pub id: &'static str,
    pub label: &'static str,
    pub prefix: &'static str,
    /// (number, name, side) of its pins.
    pub pins: &'static [(&'static str, &'static str, PinSide)],
    pub glyph: &'static str,
    /// The value it starts with.
    pub value: &'static str,
    pub tip: &'static str,
}

pub const ELEMENTS: &[Element] = &[
    Element {
        id: "MODEL_V",
        label: "式の電圧源",
        prefix: "B",
        pins: &[("+", "+", PinSide::Top), ("-", "-", PinSide::Bottom)],
        glyph: "",
        value: "V(IN)*2",
        tip: "値に書いた式の電圧を、＋と－の間に出します。V(名前) はラベルか端子の電圧、V(A,B) は 2 つの差、I(V1) は電源 V1 の電流です。min・max・limit・abs・sqrt・exp・ln・tanh・if(条件, はい, いいえ) が使えます。例: limit(V(IN)*1000, 0, V(VCC))",
    },
    Element {
        id: "MODEL_I",
        label: "式の電流源",
        prefix: "B",
        pins: &[("+", "+", PinSide::Top), ("-", "-", PinSide::Bottom)],
        glyph: "",
        value: "V(IN)/1k",
        tip: "値に書いた式の電流を、＋から外へ流し出し、－に戻します。式の書き方は「式の電圧源」と同じです。例: 5m*tanh(V(VCC)/2) (電源から引く電流。＋を GND、－を VCC につなぐ)",
    },
    Element {
        id: "MODEL_SW",
        label: "電圧で動くスイッチ",
        prefix: "S",
        pins: &[("1", "1", PinSide::Right), ("2", "2", PinSide::Right), ("C+", "C+", PinSide::Left), ("C-", "C-", PinSide::Left)],
        glyph: "",
        value: "VT=2.5 VW=0.1 RON=0.1 ROFF=10Meg",
        tip: "C+ と C- の間の電圧が VT を超えると、1 と 2 の間がつながります (抵抗 RON)。下回ると切れます (抵抗 ROFF)。VW は切り替わる幅です。リレーの接点・ロードスイッチ・リセット IC の出力などに",
    },
    Element {
        id: "MODEL_TR",
        label: "トランス",
        prefix: "T",
        pins: &[("P1", "P1", PinSide::Left), ("P2", "P2", PinSide::Left), ("S1", "S1", PinSide::Right), ("S2", "S2", PinSide::Right)],
        glyph: "transformer",
        value: "L=10m N=10 K=0.999",
        tip: "L は 1 次側のインダクタンス、N は巻数の比 (1 次 ÷ 2 次)、K は結合の度合い (1 に近いほど漏れが小さい)。P1 と S1 が同じ向きの端です。巻線の抵抗は、直列に抵抗を足して表します",
    },
    Element {
        id: "MODEL_D",
        label: "ダイオード (特性を数字で)",
        prefix: "D",
        pins: &[("A", "A", PinSide::Left), ("K", "K", PinSide::Right)],
        glyph: "diode",
        value: "IS=1e-14 N=1 RS=0.1",
        tip: "IS (飽和電流)・N (傾き)・RS (直列抵抗)・BV (降伏電圧)・CJO (容量) で特性を決めるダイオード。保護ダイオードや寄生ダイオードに。BV を書かなければ、逆向きには壊れません",
    },
    Element {
        id: "MODEL_NPN",
        label: "トランジスタ NPN (特性を数字で)",
        prefix: "Q",
        pins: &[("C", "C", PinSide::Top), ("B", "B", PinSide::Left), ("E", "E", PinSide::Bottom)],
        glyph: "npn",
        value: "IS=1e-14 BF=200",
        tip: "IS (飽和電流)・BF (電流の増幅率)・VAF (出力の傾き)・RC (コレクタの抵抗)・CJE・CJC (容量)・TF (通り抜けの時間) で特性を決めます",
    },
    Element {
        id: "MODEL_PNP",
        label: "トランジスタ PNP (特性を数字で)",
        prefix: "Q",
        pins: &[("C", "C", PinSide::Top), ("B", "B", PinSide::Left), ("E", "E", PinSide::Bottom)],
        glyph: "pnp",
        value: "IS=1e-14 BF=200",
        tip: "IS (飽和電流)・BF (電流の増幅率)・VAF (出力の傾き)・RC (コレクタの抵抗)・CJE・CJC (容量)・TF (通り抜けの時間) で特性を決めます",
    },
    Element {
        id: "MODEL_NMOS",
        label: "MOSFET N チャネル (特性を数字で)",
        prefix: "M",
        pins: &[("D", "D", PinSide::Top), ("G", "G", PinSide::Left), ("S", "S", PinSide::Bottom)],
        glyph: "nmos",
        value: "VTO=2 KP=0.5",
        tip: "VTO (しきい値)・KP (電流の係数: 電流 = KP/2 × (Vgs-VTO)²)・LAMBDA (出力の傾き)・CGS・CGD (容量) で特性を決めます。ドレインとソースの抵抗や寄生ダイオードは、別の素子で足します",
    },
    Element {
        id: "MODEL_PMOS",
        label: "MOSFET P チャネル (特性を数字で)",
        prefix: "M",
        pins: &[("D", "D", PinSide::Top), ("G", "G", PinSide::Left), ("S", "S", PinSide::Bottom)],
        glyph: "pmos",
        value: "VTO=-2 KP=0.5",
        tip: "VTO (しきい値)・KP (電流の係数: 電流 = KP/2 × (Vgs-VTO)²)・LAMBDA (出力の傾き)・CGS・CGD (容量) で特性を決めます。ドレインとソースの抵抗や寄生ダイオードは、別の素子で足します。P チャネルは VTO が負です",
    },
    Element {
        id: "MODEL_NJF",
        label: "JFET N チャネル (特性を数字で)",
        prefix: "J",
        pins: &[("D", "D", PinSide::Top), ("G", "G", PinSide::Left), ("S", "S", PinSide::Bottom)],
        glyph: "njf",
        value: "VTO=-2 BETA=1m",
        tip: "VTO (ゲートで止まる電圧)・BETA (電流の係数: 電流 = BETA × (Vgs-VTO)²)・LAMBDA・CGS・CGD で特性を決めます",
    },
    Element {
        id: "MODEL_PJF",
        label: "JFET P チャネル (特性を数字で)",
        prefix: "J",
        pins: &[("D", "D", PinSide::Top), ("G", "G", PinSide::Left), ("S", "S", PinSide::Bottom)],
        glyph: "pjf",
        value: "VTO=-2 BETA=1m",
        tip: "VTO (ゲートで止まる電圧)・BETA (電流の係数: 電流 = BETA × (Vgs-VTO)²)・LAMBDA・CGS・CGD で特性を決めます",
    },
];

/// A digital cell of the simulator (`Y…`: a gate, a flip-flop, a Schmitt input, a table), which a drawing has only when it was made from a
/// text (`model_read`): a box whose pins are its own (`CustomSymbol::pins`) and whose value is the line, `#1`, `#2` … its pins.
pub const CELL: Element = Element {
    id: "MODEL_CELL",
    label: "デジタルの素子",
    prefix: "Y",
    pins: &[],
    glyph: "",
    value: "",
    tip: "ゲート・フリップフロップ・シュミット入力などを、シミュレータの文のまま入れた箱です。値の #1・#2 … がピンの番号、続く数字は出力の抵抗・しきい値 (電源に対する割合)・ヒステリシス、td が遅れの時間です",
};

impl Element {
    pub fn symbol(&self) -> CustomSymbol {
        CustomSymbol {
            name: self.id.into(),
            prefix: self.prefix.into(),
            pins: self.pins.iter().map(|(number, name, side)| SymPin { number: (*number).into(), name: (*name).into(), side: *side, sim_only: false, gap: 0, kind: None, unit: 0 }).collect(),
            glyph: self.glyph.into(),
            art: self.art(),
            ..Default::default()
        }
    }

    /// The picture of an element with no standard symbol: the circle of a source with its + or its arrow, a switch's contact.
    pub fn art(&self) -> Option<SymArt> {
        let line = |pts: &[[f32; 2]]| ArtShape::Line { pts: pts.to_vec() };
        let word = |at: [f32; 2], text: &str, size: f32| ArtShape::Text { at, text: text.into(), size };
        let circle = |r: f32| ArtShape::Circle { c: [0.0, 0.0], r };
        let leads = [line(&[[0.0, -2.0], [0.0, -1.4]]), line(&[[0.0, 1.4], [0.0, 2.0]])];
        let shapes = match self.id {
            "MODEL_V" => vec![circle(1.4), word([0.0, -0.75], "+", 0.9), word([0.0, 0.1], "f(V)", 0.75), word([0.0, 0.85], "-", 0.9)],
            "MODEL_I" => vec![circle(1.4), line(&[[0.0, 1.0], [0.0, -1.0]]), line(&[[-0.35, -0.45], [0.0, -1.0], [0.35, -0.45]]), word([0.8, 0.35], "f", 0.75)],
            // the leads of 1 and 2 at the right, the contact between them
            "MODEL_SW" => {
                return Some(SymArt { shapes: vec![line(&[[2.0, -1.0], [0.9, -1.0]]), line(&[[2.0, 1.0], [0.9, 1.0]]), line(&[[0.9, 1.0], [0.25, -0.75]]), ArtShape::Circle { c: [0.9, -1.0], r: 0.12 }, ArtShape::Circle { c: [0.9, 1.0], r: 0.12 }, word([-1.35, -1.0], "C+", 0.75), word([-1.35, 1.0], "C-", 0.75)], no_names: true, ..Default::default() });
            }
            _ => return None,
        };
        Some(SymArt { shapes: leads.into_iter().chain(shapes).collect(), no_box: true, no_names: true, ..Default::default() })
    }
}

pub fn element(id: &str) -> Option<&'static Element> {
    ELEMENTS.iter().find(|e| e.id == id).or((id == CELL.id).then_some(&CELL))
}

/// The value of `KEY=…` in a value line.
fn get<'a>(value: &'a str, key: &str) -> Option<&'a str> {
    value.split_whitespace().find_map(|w| w.split_once('=').filter(|(k, _)| k.eq_ignore_ascii_case(key)).map(|(_, v)| v))
}

/// The cards of a model element (`nodes` in the order of its pins), and its `.model` line. None: not one of them.
pub(crate) fn cards(sym: &CustomSymbol, refdes: &str, value: &str, nodes: &[String]) -> Option<(String, String)> {
    let e = element(&sym.name)?;
    let n = |i: usize| nodes.get(i).map_or("0", String::as_str);
    let r = if refdes.starts_with(e.prefix) { refdes.to_string() } else { format!("{}{refdes}", e.prefix) };
    Some(match e.id {
        "MODEL_V" => (format!("{r} {} {} V={value}", n(0), n(1)), String::new()),
        // SPICE's I= runs through the source from its first node to its second; ours comes out of +
        "MODEL_I" => (format!("{r} {} {} I={value}", n(1), n(0)), String::new()),
        "MODEL_SW" => (format!("{r} {} {} {} {} M{r}", n(0), n(1), n(2), n(3)), format!(".model M{r} SW({value})")),
        "MODEL_TR" => {
            let (l, ratio, k) = (get(value, "L").unwrap_or("10m"), get(value, "N").unwrap_or("1"), get(value, "K").unwrap_or("0.999"));
            let bare = |v: &str| v.trim_start_matches('{').trim_end_matches('}').to_string();
            let (l1, ratio) = (bare(l), bare(ratio));
            (format!("L{r}P {} {} {l}\nL{r}S {} {} {{({l1})/(({ratio})*({ratio}))}}\nK{r} L{r}P L{r}S {k}", n(0), n(1), n(2), n(3)), String::new())
        }
        "MODEL_NPN" | "MODEL_PNP" | "MODEL_NJF" | "MODEL_PJF" => (format!("{r} {} {} {} M{r}", n(0), n(1), n(2)), format!(".model M{r} {}({value})", &e.id[6..])),
        "MODEL_NMOS" | "MODEL_PMOS" => (format!("{r} {} {} {} {} M{r}", n(0), n(1), n(2), n(2)), format!(".model M{r} {}({value})", &e.id[6..])),
        "MODEL_CELL" => {
            // (the last number first, so that #1 does not take the head of #12)
            let line = (1..=nodes.len()).rev().fold(value.to_string(), |l, k| l.replace(&format!("#{k}"), n(k - 1)));
            (format!("{r} {line}"), String::new())
        }
        _ => (format!("{r} {} {} M{r}", n(0), n(1)), format!(".model M{r} D({value})")),
    })
}

/// A pin of the part: a terminal of the model.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Terminal {
    pub number: String,
    pub name: String,
}

/// The model made from a drawing.
#[derive(Clone, Debug, PartialEq)]
pub struct Made {
    pub text: String,
    /// The pin numbers in the order of the model's terminals.
    pub pins: Vec<String>,
    /// What to know about it (a pin joined to nothing, a ground with no pin for it).
    pub notes: Vec<String>,
    /// The figures it uses, with their values.
    pub used: Vec<(String, f64)>,
    /// A maker's model is in it: the part may not be passed on.
    pub vendor: bool,
}

/// The figures of `ModelSheet::values`: `NAME = 1.5k`, a line each; Err names the line that cannot be read.
pub fn own_values(text: &str, number: impl Fn(&str) -> Option<f64>) -> Result<BTreeMap<String, f64>, String> {
    let mut out = BTreeMap::new();
    for (i, l) in text.lines().enumerate().filter(|(_, l)| !l.trim().is_empty() && !l.trim_start().starts_with('#')) {
        let (k, v) = l.split_once('=').ok_or_else(|| format!("値の {} 行目: 「名前 = 数字」の形で書いてください (例: RON = 0.05)", i + 1))?;
        let k = k.trim();
        if !is_name(k) {
            return Err(format!("値の {} 行目: 名前「{k}」は、英字で始まる英数字と _ だけにしてください", i + 1));
        }
        let v = number(v.trim()).ok_or_else(|| format!("値の {} 行目: 「{}」は数字として読めません (例: 0.05 / 1.5k / 100n)", i + 1, v.trim()))?;
        out.insert(k.to_ascii_uppercase(), v);
    }
    Ok(out)
}

fn is_name(s: &str) -> bool {
    s.starts_with(|c: char| c.is_ascii_alphabetic()) && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// The names in the braces of a value (`{2*VF+0.1}` → VF); functions (`{sqrt(X)}`) are not names.
pub fn names_in(value: &str) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    let mut rest = value;
    while let Some(a) = rest.find('{') {
        let Some(b) = rest[a..].find('}') else { break };
        let inner: Vec<char> = rest[a + 1..a + b].chars().collect();
        let mut i = 0;
        while i < inner.len() {
            let start = i;
            while i < inner.len() && (inner[i].is_ascii_alphanumeric() || inner[i] == '_' || inner[i] == '.') {
                i += 1;
            }
            let word: String = inner[start..i].iter().collect();
            if is_name(&word) && inner.get(i) != Some(&'(') && !out.contains(&word.to_ascii_uppercase()) {
                out.push(word.to_ascii_uppercase());
            }
            i = i.max(start + 1);
        }
        rest = &rest[a + b + 1..];
    }
    out
}

/// `V(net)` and `V(a,b)` of an expression with the nodes' names in place of the nets'; Err: the net that is not in the drawing.
pub(crate) fn with_nodes(expr: &str, node: &dyn Fn(&str) -> Option<String>) -> Result<String, String> {
    let c: Vec<char> = expr.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < c.len() {
        let starts = matches!(c[i], 'v' | 'V') && c.get(i + 1) == Some(&'(') && !(i > 0 && (c[i - 1].is_ascii_alphanumeric() || c[i - 1] == '_'));
        match starts.then(|| c[i..].iter().position(|x| *x == ')')).flatten() {
            Some(end) => {
                let inside: String = c[i + 2..i + end].iter().collect();
                let nets: Vec<String> = inside.split(',').map(|n| node(n.trim()).ok_or_else(|| n.trim().to_string())).collect::<Result<_, _>>()?;
                out.push_str(&format!("V({})", nets.join(",")));
                i += end + 1;
            }
            None => {
                out.push(c[i]);
                i += 1;
            }
        }
    }
    Ok(out)
}

/// A number as SPICE and a person both read it: 3.3, 0.05, 1e-9.
fn plain(v: f64) -> String {
    if v == 0.0 || (1e-3..1e6).contains(&v.abs()) { format!("{v}") } else { format!("{v:e}") }
}

/// A name for a node: letters, digits and `_`; the signs of an op amp's inputs as p and n.
fn node_name(net: &str) -> String {
    let s: String = net.replace(['\u{2212}', '\u{2013}'], "-").chars().map(|c| match c {
        '+' => 'p',
        '-' => 'n',
        c if c.is_ascii_alphanumeric() || c == '_' => c.to_ascii_lowercase(),
        _ => '_',
    }).collect();
    if s.is_empty() { "n".into() } else { s }
}

/// Port places beside a drawing: the pins of the left side of the symbol in a column at its left, the others at its right.
pub fn ports_beside(s: &Schematic, terminals: &[(Terminal, PinSide)]) -> Vec<crate::SheetPort> {
    let pts: Vec<crate::Pt> = s.components.iter().flat_map(|c| c.pins()).map(|p| p.1).chain(s.wires.iter().flat_map(|w| [w.a, w.b])).collect();
    let (x0, x1) = (pts.iter().map(|p| p.0).min().unwrap_or(-10), pts.iter().map(|p| p.0).max().unwrap_or(10));
    let y0 = pts.iter().map(|p| p.1).min().unwrap_or(-6);
    let (mut left, mut right) = (0, 0);
    let mut out: Vec<crate::SheetPort> = vec![];
    for (t, side) in terminals {
        if out.iter().any(|p| p.name == t.name) {
            continue;
        }
        let at_left = matches!(side, PinSide::Left | PinSide::Top);
        let row = if at_left { &mut left } else { &mut right };
        out.push(crate::SheetPort { pos: (if at_left { x0 - 8 } else { x1 + 8 }, y0 + 4 * *row), name: t.name.clone(), dir: crate::PortDir::Io });
        *row += 1;
    }
    out
}

/// The sheet with a port for every terminal: those it has not yet stand beside the drawing, joined by their names. For a drawing made
/// without the desk (`ccad`), where the pins are nets named by labels.
pub fn with_ports(sheet: &Schematic, terminals: &[(Terminal, PinSide)]) -> Schematic {
    let mut s = sheet.clone();
    let new = ports_beside(&s, terminals).into_iter().filter(|p| !s.ports.iter().any(|q| q.name == p.name)).collect::<Vec<_>>();
    s.ports.extend(new);
    s
}

/// The drawing as a `.subckt` called `name` with the part's pins as its terminals, `values` the figures that braces may name.
/// Err: every reason it cannot be made, in words for the person.
pub fn to_subckt(sheet: &Schematic, name: &str, terminals: &[Terminal], values: &BTreeMap<String, f64>) -> Result<Made, Vec<String>> {
    let mut errors: Vec<String> = vec![];
    let mut notes: Vec<String> = vec![];
    let mut s = sheet.flat().into_owned();
    if !s.components.iter().any(|c| !c.kind.is_power_symbol()) {
        return Err(vec!["図に素子がありません。左の一覧から素子を置いて、端子 (だいだい色の札) につないでください".into()]);
    }
    // a port and a label of its name are one net, as on a child sheet
    for p in &sheet.ports {
        s.labels.push(Label { pos: p.pos, text: p.name.clone() });
    }
    for p in sheet.ports.iter().filter(|p| !terminals.iter().any(|t| t.name == p.name)) {
        errors.push(format!("端子「{}」は、部品のピンにありません。名前をピンに合わせるか、消してください", p.name));
    }
    // each terminal's node; pins on one net (two GND pins) are joined by a very small resistor, as a node cannot be two terminals
    let mut taken: Vec<String> = vec!["0".into()];
    let mut fresh = |base: String| {
        let mut n = base.clone();
        let mut k = 2;
        while taken.contains(&n) {
            n = format!("{base}_{k}");
            k += 1;
        }
        taken.push(n.clone());
        n
    };
    let mut of_net: HashMap<String, String> = HashMap::new();
    let mut nodes: Vec<String> = vec![];
    let mut ties = String::new();
    // the terminals no part is on (an expression may still read them)
    let mut loose: Vec<usize> = vec![];
    for (i, t) in terminals.iter().enumerate() {
        let node = fresh(node_name(&t.name));
        // the pins of one name share one port
        let first = terminals.iter().position(|x| x.name == t.name).unwrap_or(i);
        let net = if first < i {
            ties.push_str(&format!("RTIE{i} {node} {} 1m\n", nodes[first]));
            None
        } else {
            match sheet.ports.iter().find(|p| p.name == t.name) {
                None => {
                    errors.push(format!("ピン {} ({}) の端子が図にありません。「端子を並べ直す」で戻せます", t.number, t.name));
                    None
                }
                Some(p) => {
                    let net = net_at(&s, p.pos);
                    if net.is_none() {
                        loose.push(i);
                    }
                    net
                }
            }
        };
        if let Some(net) = net {
            match of_net.get(&net) {
                Some(other) => ties.push_str(&format!("RTIE{i} {node} {other} 1m\n")),
                None => {
                    of_net.insert(net, node.clone());
                }
            }
        }
        nodes.push(node);
    }
    let nets = extract(&s);
    if nets.iter().any(|n| n.name == "GND") && !of_net.contains_key("GND") {
        of_net.insert("GND".into(), "0".into());
        notes.push("この部品には GND という名前のピンが無いので、図の GND は、部品を置いた回路図の GND (0 V) につながります".into());
    }
    // node 0 of the circuit the part is put in, for a part that has a GND pin of its own
    if nets.iter().any(|n| n.name == "0") && !of_net.contains_key("0") {
        of_net.insert("0".into(), "0".into());
    }
    let mut at_pin: HashMap<(String, String), String> = HashMap::new();
    for n in &nets {
        let node = of_net.entry(n.name.clone()).or_insert_with(|| fresh(node_name(&n.name))).clone();
        for p in &n.pins {
            at_pin.insert((p.refdes.clone(), p.pin.clone()), node.clone());
        }
    }
    // the values: the figures they name, the nets of their expressions
    let find = |net: &str| -> Option<String> {
        if net == "0" {
            return Some("0".into());
        }
        let exact = |want: &dyn Fn(&str) -> bool| of_net.iter().find(|(k, _)| want(k)).map(|(_, v)| v.clone());
        exact(&|k| k == net).or_else(|| exact(&|k| k.eq_ignore_ascii_case(net))).or_else(|| {
            // a label that is not the net's own name (two labels on one net), a port
            if let Some(i) = terminals.iter().position(|t| t.name.eq_ignore_ascii_case(net)).filter(|i| loose.contains(i)) {
                return Some(nodes[i].clone());
            }
            let pos = s.labels.iter().find(|l| l.text.eq_ignore_ascii_case(net)).map(|l| l.pos)?;
            of_net.get(&net_at(&s, pos)?).cloned()
        })
    };
    let mut used: Vec<(String, f64)> = vec![];
    let mut fixed: Vec<(usize, String)> = vec![];
    for (i, c) in s.components.iter().enumerate().filter(|(_, c)| !c.kind.is_power_symbol()) {
        for n in names_in(&c.value) {
            match values.get(&n) {
                Some(v) if !used.iter().any(|u| u.0 == n) => used.push((n, *v)),
                Some(_) => {}
                None => errors.push(format!("{}: 値の {{{n}}} という名前の数字がありません。「値」の欄に「{n} = 数字」を書くか、部品の定格の表に足してください", c.refdes)),
            }
        }
        if c.value.matches('{').count() != c.value.matches('}').count() {
            errors.push(format!("{}: 値「{}」の {{ }} の数が合っていません", c.refdes, c.value));
        }
        let kind = c.custom.as_ref().and_then(|x| element(&x.name)).map(|e| e.id);
        // (a capacitor may be given by its charge: Q=…V(a,b)…)
        if matches!(kind, Some("MODEL_V" | "MODEL_I")) || (c.kind == Kind::Capacitor && c.value.contains(['V', 'v']) && c.value.contains('(')) {
            if c.value.trim().is_empty() {
                errors.push(format!("{}: 式が空です", c.refdes));
            }
            match with_nodes(&c.value, &find) {
                Ok(v) => fixed.push((i, v)),
                Err(net) => errors.push(format!("{}: 式の V({net}) の「{net}」という名前のネットが図にありません。ネットにラベルを付けるか、端子の名前を書いてください", c.refdes)),
            }
        }
        match c.kind {
            Kind::Header(_) => errors.push(format!("{}: ピンヘッダはモデルに入れられません", c.refdes)),
            Kind::Custom if kind.is_none() && c.custom.as_ref().is_none_or(|x| x.sim.is_none()) => errors.push(format!("{} ({}): シミュレーションのモデルが無い部品です。モデルのある部品か、基本の素子に替えてください", c.refdes, c.value)),
            _ => {}
        }
    }
    if !errors.is_empty() {
        return Err(errors);
    }
    for i in loose {
        let read = |v: &str| v.split(['(', ')', ',']).any(|w| w == nodes[i]);
        if !fixed.iter().any(|(_, v)| read(v)) {
            notes.push(format!("ピン {} ({}) は、どこにもつながっていません", terminals[i].number, terminals[i].name));
        }
    }
    for (i, v) in fixed {
        s.components[i].value = v;
    }
    let vendor = s.components.iter().filter_map(|c| c.custom.as_ref()?.sim.as_ref()?.origin.as_ref()).any(|o| o.kind == crate::OriginKind::Vendor);
    let nd = |r: &str, p: &str| at_pin.get(&(r.to_string(), p.to_string())).cloned().unwrap_or_else(|| format!("nc_{}_{}", node_name(r), node_name(p)));
    let body = crate::spice::model_body(&s, &nd);
    let params = if used.is_empty() { String::new() } else { format!(" params: {}", used.iter().map(|(k, v)| format!("{k}={}", plain(*v))).collect::<Vec<_>>().join(" ")) };
    let mut text = format!("* {name}: made from the equivalent circuit drawn in circuitCad\n.subckt {name} {}{params}\n{ties}{}{}.ends {name}\n", nodes.join(" "), body.cards, body.models);
    text.push_str(&body.subckts);
    Ok(Made { text, pins: terminals.iter().map(|t| t.number.clone()).collect(), notes, used, vendor })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{PortDir, SheetPort, Wire};

    /// A sheet of parts joined by labels: (part, value, nets of its pins); the ports are the names in `ports`.
    fn sheet(parts: &[(&str, &str, &[&str])], ports: &[&str]) -> Schematic {
        let mut s = Schematic::default();
        for (k, (what, value, nets)) in parts.iter().enumerate() {
            let at = (20 * k as i32, 0);
            let i = match *what {
                "R" => s.add(Kind::Resistor, at, 0),
                "C" => s.add(Kind::Capacitor, at, 0),
                "V" => s.add(Kind::VSource, at, 0),
                id => s.add_custom(element(id).unwrap().symbol(), value, "", at, 0),
            };
            s.components[i].value = value.to_string();
            for ((_, p), net) in s.components[i].pins().into_iter().zip(*nets) {
                s.labels.push(Label { pos: p, text: net.to_string() });
            }
        }
        for (k, p) in ports.iter().enumerate() {
            s.ports.push(SheetPort { pos: (4 * k as i32, 40), name: p.to_string(), dir: PortDir::Io });
        }
        s
    }

    fn pins(names: &[&str]) -> Vec<Terminal> {
        names.iter().enumerate().map(|(i, n)| Terminal { number: (i + 1).to_string(), name: n.to_string() }).collect()
    }

    fn made(s: &Schematic, names: &[&str], values: &[(&str, f64)]) -> Made {
        to_subckt(s, "X1", &pins(names), &values.iter().map(|(k, v)| (k.to_string(), *v)).collect()).unwrap()
    }

    #[test]
    fn an_amplifier_by_an_expression() {
        let s = sheet(&[("R", "1Meg", &["IN+", "IN-"]), ("MODEL_V", "limit({GAIN}*V(IN+,IN-), 0, V(VCC))", &["MID", "GND"]), ("R", "50", &["MID", "OUT"])], &["IN+", "IN-", "VCC", "GND", "OUT", "NR"]);
        let bare = { let mut b = s.clone(); b.ports.pop(); b };
        let m = made(&bare, &["IN+", "IN-", "VCC", "GND", "OUT"], &[("GAIN", 1e5), ("VF", 0.7)]);
        assert!(m.text.contains(".subckt X1 inp inn vcc gnd out params: GAIN=100000\n"), "{}", m.text);
        assert!(m.text.contains("B1 mid gnd V=limit({GAIN}*V(inp,inn), 0, V(vcc))\n"), "{}", m.text);
        assert!(m.text.contains("R1 inp inn 1Meg\n") && m.text.contains("R2 mid out 50\n") && m.text.trim_end().ends_with(".ends X1"), "{}", m.text);
        assert_eq!(m.pins, ["1", "2", "3", "4", "5"]);
        assert_eq!(m.used, [("GAIN".to_string(), 1e5)]);
        // VCC is only read by the expression: no part is on it
        assert!(m.notes.is_empty(), "{:?}", m.notes);
        let m = made(&s, &["IN+", "IN-", "VCC", "GND", "OUT", "NR"], &[("GAIN", 1e5)]);
        assert_eq!(m.notes.len(), 1, "{:?}", m.notes);
    }

    #[test]
    fn a_relay_has_its_coil_and_its_contact() {
        let s = sheet(&[("R", "125", &["A1", "A2"]), ("MODEL_SW", "VT=3.5 VW=0.2 RON=0.05 ROFF=1G", &["COM", "NO", "A1", "A2"])], &["A1", "A2", "COM", "NO"]);
        let m = made(&s, &["A1", "A2", "COM", "NO"], &[]);
        assert!(m.text.contains("S1 com no a1 a2 MS1\n.model MS1 SW(VT=3.5 VW=0.2 RON=0.05 ROFF=1G)\n"), "{}", m.text);
        assert!(m.notes.is_empty(), "{:?}", m.notes);
    }

    #[test]
    fn two_pins_of_one_name_and_one_net_of_two_pins() {
        // GND twice on the part, and A and B on the same net of the drawing
        let mut s = sheet(&[("R", "1k", &["A", "GND"])], &["A", "B", "GND"]);
        s.wires.push(Wire { a: s.ports[0].pos, b: s.ports[1].pos });
        let m = made(&s, &["A", "GND", "B", "GND"], &[]);
        assert!(m.text.contains(".subckt X1 a gnd b gnd_2\n"), "{}", m.text);
        assert_eq!(m.text.matches("RTIE").count(), 2, "{}", m.text);
        assert!(m.text.contains("R1 a gnd 1k") || m.text.contains("R1 b gnd 1k"), "{}", m.text);
    }

    #[test]
    fn a_ground_without_a_pin_is_the_circuits_own() {
        let s = sheet(&[("C", "10p", &["A", "GND"])], &["A"]);
        let m = made(&s, &["A"], &[]);
        assert!(m.text.contains("C1 a 0 10p\n") && m.notes[0].contains("GND"), "{} {:?}", m.text, m.notes);
    }

    #[test]
    fn what_cannot_be_made_is_said() {
        let vals = BTreeMap::new();
        let e = |s: &Schematic, names: &[&str]| to_subckt(s, "X1", &pins(names), &vals).unwrap_err().join("\n");
        assert!(e(&Schematic::default(), &["A"]).contains("素子がありません"));
        let s = sheet(&[("R", "{RX}", &["A", "B"]), ("MODEL_V", "V(NOWHERE)", &["A", "B"])], &["A", "C"]);
        let said = e(&s, &["A", "B"]);
        for part in ["端子「C」", "ピン 2 (B)", "{RX}", "V(NOWHERE)"] {
            assert!(said.contains(part), "{part}: {said}");
        }
    }

    #[test]
    fn names_and_own_values() {
        assert_eq!(names_in("{2*VF+0.1} x {sqrt(Ron)} 1e3"), ["VF", "RON"]);
        assert_eq!(names_in("10k"), Vec::<String>::new());
        let number = |s: &str| s.parse().ok();
        assert_eq!(own_values("# note\nRon = 0.5\n\nk1=2", number).unwrap(), BTreeMap::from([("RON".to_string(), 0.5), ("K1".to_string(), 2.0)]));
        assert!(own_values("Ron 0.5", number).unwrap_err().contains("1 行目"));
        assert!(own_values("ok=1\n2x=3", number).unwrap_err().contains("2 行目"));
    }
}
