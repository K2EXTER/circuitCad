//! Parts that meet a need: "a coil of 100 µH for 1 A", "a MOSFET for 24 V and 3 A that a 3.3 V pin switches". One entry of `KINDS` is a kind
//! of part with what is asked for it; `find` goes through the library, leaves out what does not do, and puts the closest fit first: enough
//! margin before too little, then the part that is least larger than it has to be. A condition left empty is no condition.
//!
//! What was found can be narrowed like a parts shop's table: `facets` lists the values of each column with how many parts have them,
//! `narrow` keeps the parts with the values picked, and `one_per_series` leaves the best value of each series.
//!
//! The numbers are the parts' own: their ratings (`PartRatings`), the rows of the rating table where a rating has no field of its own (an on
//! resistance, a trr), the data sheets' limits (`tables`) and, for fuses, the tables they are made from (`fuse`, `ptc`). A part without a
//! number that is asked for is left out and counted (`Answer::unknown`), not guessed.

use crate::PartDef;
use crate::tables::{Check, Limit};
use std::collections::HashMap;
use std::sync::OnceLock;

/// One thing asked for.
pub struct Field {
    /// The name on the command line ("v").
    pub key: &'static str,
    pub label: &'static str,
    pub unit: &'static str,
    pub example: &'static str,
    pub tip: &'static str,
    /// Asked only of some circuits (a peak, an inrush); the others are what the part is chosen by.
    pub optional: bool,
}

/// A kind of part one can ask for.
pub struct Kind {
    pub id: &'static str,
    pub name: &'static str,
    pub about: &'static str,
    pub fields: &'static [Field],
    /// The variants to pick from, the first the usual one; empty when there is one.
    pub picks: &'static [&'static str],
    pub columns: &'static [&'static str],
    run: fn(&Need, &[PartDef]) -> Answer,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mount {
    #[default]
    Any,
    Smd,
    Leaded,
}

/// What is asked: a value for each field of the kind (None: left empty), the variant and how it is mounted.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Need {
    pub values: Vec<Option<f64>>,
    pub pick: usize,
    pub mount: Mount,
}

impl Need {
    fn get(&self, k: usize) -> Option<f64> {
        self.values.get(k).copied().flatten()
    }
    /// A field's value, NaN when it is left empty: every comparison with it is then false, so nothing is left out by it.
    fn asked(&self, k: usize) -> f64 {
        self.get(k).unwrap_or(f64::NAN)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub name: String,
    pub maker: String,
    /// The package or size as the parts list says it ("0603 (1608)", "SOT-23").
    pub size: String,
    /// One text for each of the kind's columns.
    pub cells: Vec<String>,
    /// What to watch with this part here.
    pub caution: Option<String>,
    /// Smaller is better.
    pub score: f64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Answer {
    /// The best first.
    pub found: Vec<Found>,
    /// Parts left out because the library has no number for something asked.
    pub unknown: usize,
}

const fn field(key: &'static str, label: &'static str, unit: &'static str, example: &'static str, tip: &'static str) -> Field {
    Field { key, label, unit, example, tip, optional: false }
}

const fn extra(key: &'static str, label: &'static str, unit: &'static str, tip: &'static str) -> Field {
    Field { key, label, unit, example: "", tip, optional: true }
}

pub const KINDS: &[Kind] = &[
    Kind {
        id: "coil",
        name: "コイル",
        about: "値と、流す電流から選びます。電源のコイルは、流れる電流の山 (ピーク) が飽和電流より小さいものにします",
        fields: &[
            field("l", "インダクタンス", "H", "100u", "欲しい値。近い値の品を出します (±20 % まで)"),
            field("i", "流す電流", "A", "0.5", "流し続ける電流 (実効値)。定格電流がこれより大きい品を出します"),
            extra("peak", "電流の山", "A", "一瞬でも流れる最大の電流。空けておくと、流す電流と同じとして飽和電流と比べます。スイッチング電源では、流す電流 + リップルの半分"),
        ],
        picks: &["どれでも", "電源用", "高周波用"],
        columns: &["値", "定格電流", "飽和電流", "DCR"],
        run: coils,
    },
    Kind {
        id: "cap",
        name: "コンデンサ",
        about: "容量と、かかる電圧から選びます。電解とタンタルは、かかる電圧に余裕のある耐圧にします",
        fields: &[
            field("c", "容量", "F", "100u", "欲しい容量。近い値の品を出します (20 % 少ないものから 2 倍まで)"),
            field("v", "かかる電圧", "V", "12", "コンデンサにかかる最大の電圧"),
            extra("ripple", "リップル電流", "A", "充電と放電で流れる電流 (実効値)。入れると、許容リップル電流が表にある品だけになります"),
        ],
        picks: &["どれでも", "積層セラミック", "電解", "タンタル", "フィルム", "高分子"],
        columns: &["容量", "耐圧", "種類", "許容リップル電流"],
        run: caps,
    },
    Kind {
        id: "fuse",
        name: "ヒューズ",
        about: "ふだんの電流では切れず、過電流では切れるものを選びます。定格は、ふだんの電流の 1.33 倍以上 (定格の 75 % まで) にします",
        fields: &[
            field("i", "ふだんの電流", "A", "1", "正常なときに流れ続ける最大の電流"),
            field("v", "回路の電圧", "V", "12", "切れたあとにかかる電圧。定格電圧がこれ以上の品を出します"),
            extra("surge", "突入電流の I²t", "A²s", "電源を入れた瞬間の電流の 2 乗 × 時間。大きなコンデンサ C を、抵抗 R を通して電圧 V に充電するなら C × V² ÷ (2 × R)。溶断の I²t がこの 2.5 倍以上の品を出します (ポリスイッチでは使いません)"),
            extra("over", "切りたい過電流", "A", "故障のときに流れる電流。入れると、この電流で 60 秒以内に切れる品だけになり、切れるまでの時間が出ます"),
        ],
        picks: &["切れたら替える", "切れても戻る (ポリスイッチ)"],
        columns: &["定格・保持電流", "最大の電圧", "速さ", "溶断の I²t", "切れるまで"],
        run: fuses,
    },
    Kind {
        id: "mosfet",
        name: "MOSFET (スイッチ)",
        about: "切り替える電圧と電流、ゲートに出せる電圧から選びます。オン抵抗は、そのゲートの電圧で保証されている最大の値です",
        fields: &[
            field("v", "切り替える電圧", "V", "12", "MOSFET が切れているときにかかる電圧 (P チャネルも正の数で)"),
            field("i", "流す電流", "A", "2", "入っているときに流し続ける電流 (P チャネルも正の数で)"),
            field("gate", "ゲートの電圧", "V", "5", "入れるときにゲートとソースの間にかけられる電圧。マイコンのピンから直接なら 3.3 か 5"),
        ],
        picks: &["N チャネル", "P チャネル"],
        columns: &["最大電圧", "最大電流", "オン抵抗", "そのゲート電圧", "熱になる電力", "温度上昇"],
        run: mosfets,
    },
    Kind {
        id: "transistor",
        name: "トランジスタ",
        about: "かかる電圧と流す電流から選びます。小さなリレーや LED のスイッチ、増幅に",
        fields: &[
            field("v", "かかる電圧", "V", "12", "コレクタとエミッタの間にかかる最大の電圧 (PNP も正の数で)"),
            field("i", "流す電流", "A", "0.1", "コレクタに流す最大の電流 (PNP も正の数で)"),
            extra("hfe", "hFE の最小", "倍", "電流増幅率がこれ以上と保証されている品だけにします"),
        ],
        picks: &["NPN", "PNP"],
        columns: &["最大電圧", "最大電流", "hFE", "許容損失"],
        run: transistors,
    },
    Kind {
        id: "diode",
        name: "ダイオード",
        about: "逆向きにかかる電圧と、流す電流から選びます。速く切り替わる電源には、ショットキーか逆回復の速いもの",
        fields: &[
            field("v", "逆向きの電圧", "V", "24", "逆向きにかかる最大の電圧。交流なら実効値の 1.41 倍 (整流のあとにコンデンサがあると、その 2 倍かかることがあります)"),
            field("i", "流す電流", "A", "1", "順方向に流す平均の電流"),
        ],
        picks: &["どれでも", "ショットキー", "整流・スイッチング"],
        columns: &["最大の逆電圧", "定格電流", "順方向電圧", "逆回復"],
        run: diodes,
    },
    Kind {
        id: "zener",
        name: "ツェナーダイオード",
        about: "一定にしたい電圧と、熱にしてよい電力から選びます",
        fields: &[
            field("v", "ツェナー電圧", "V", "5.1", "作りたい電圧、または押さえたい電圧。±10 % の中で近い品を出します"),
            field("p", "熱になる電力", "W", "0.2", "ツェナー電圧 × 流れる最大の電流"),
        ],
        picks: &[],
        columns: &["電圧の範囲", "測る電流", "許容損失"],
        run: zeners,
    },
    Kind {
        id: "tvs",
        name: "サージ保護 (TVS)",
        about: "電源や信号の線の電圧と、守る部品が耐える電圧から選びます。ふだんは流れず、サージが来た瞬間だけ電圧を押さえます",
        fields: &[
            field("v", "線のふだんの電圧", "V", "12", "線にふだんかかる最大の電圧。これ以上のスタンドオフ電圧の品を出します"),
            extra("max", "守る部品の最大電圧", "V", "守りたい部品の絶対最大定格。入れると、押さえた電圧がこれより低い品だけになります"),
        ],
        picks: &["片方向 (直流の線)", "双方向 (交流・プラスマイナスに振れる線)"],
        columns: &["スタンドオフ", "押さえた電圧", "そのときの電流"],
        run: tvses,
    },
    Kind {
        id: "regulator",
        name: "レギュレータ",
        about: "入力と出力の電圧、流す電流から、出力の電圧が決まっている品を選びます。リニアは部品が少なくて静か、降圧は熱くなりにくい代わりにコイルが要ります",
        fields: &[
            field("vin", "入力の電圧", "V", "12", "レギュレータに入れる最大の電圧"),
            field("vout", "出力の電圧", "V", "5", "作りたい電圧。出力の電圧が決まっている品だけを出します (抵抗で決める品は出ません)"),
            field("i", "流す電流", "A", "0.5", "つなぐ回路が使う最大の電流"),
        ],
        picks: &["どれでも", "リニア (コイルなし)", "降圧 (コイルが要る)"],
        columns: &["出力", "最大の入力", "最大電流", "熱になる電力", "温度上昇"],
        run: regulators,
    },
];

/// The kind of this id or name.
pub fn kind(id: &str) -> Option<&'static Kind> {
    KINDS.iter().find(|k| k.id.eq_ignore_ascii_case(id) || k.name == id)
}

/// The parts of `library` that do, the best first; the message says what is missing in the need.
pub fn find(kind: &Kind, need: &Need, library: &[PartDef]) -> Result<Answer, String> {
    for (k, f) in kind.fields.iter().enumerate() {
        match need.get(k) {
            Some(v) if !(v.is_finite() && v > 0.0) => return Err(format!("「{}」は、0 より大きい数で入れてください", f.label)),
            _ => {}
        }
    }
    let mut a = (kind.run)(need, library);
    a.found.sort_by(|x, y| x.score.total_cmp(&y.score).then_with(|| x.name.cmp(&y.name)));
    Ok(a)
}

/// Of each series its first part only (the best, as `find` orders them).
pub fn one_per_series(found: Vec<&Found>) -> Vec<&Found> {
    let mut seen = std::collections::HashSet::new();
    found.into_iter().filter(|f| family_of(&f.name).is_none_or(|k| seen.insert(k))).collect()
}

/// The columns of the answer's table after the part's name.
pub fn columns(kind: &Kind) -> Vec<&'static str> {
    ["メーカー"].into_iter().chain(kind.columns.iter().copied()).chain(["大きさ"]).collect()
}

/// A part's texts under `columns`.
pub fn cells(f: &Found) -> Vec<&str> {
    [f.maker.as_str()].into_iter().chain(f.cells.iter().map(String::as_str)).chain([f.size.as_str()]).collect()
}

/// Columns worked out for this need: every part has its own value, so there is nothing to pick.
const WORKED_OUT: [&str; 3] = ["熱になる電力", "温度上昇", "切れるまで"];

/// What is picked in each column of `columns` (a value is any of the picked ones; an empty set is no condition).
pub type Picked = Vec<std::collections::BTreeSet<String>>;

fn passes(f: &Found, picked: &Picked, but: Option<usize>) -> bool {
    cells(f).iter().zip(picked).enumerate().all(|(k, (c, p))| p.is_empty() || but == Some(k) || p.contains(*c))
}

/// The parts with the picked values, in the same order.
pub fn narrow<'a>(found: &'a [Found], picked: &Picked) -> Vec<&'a Found> {
    found.iter().filter(|f| passes(f, picked, None)).collect()
}

/// The values of one column to pick from.
#[derive(Clone, Debug, PartialEq)]
pub struct Facet {
    /// Its place in `columns`.
    pub column: usize,
    pub title: &'static str,
    /// The values small to large, each with the parts it would leave together with what is picked in the other columns.
    pub values: Vec<(String, usize)>,
}

/// The columns with something to pick. A picked value stays in its list with 0 when nothing has it any more, to be let go.
pub fn facets(kind: &Kind, found: &[Found], picked: &Picked) -> Vec<Facet> {
    let mut out = vec![];
    for (k, title) in columns(kind).into_iter().enumerate().filter(|(_, t)| !WORKED_OUT.contains(t)) {
        let mut n: HashMap<&str, usize> = HashMap::new();
        for f in found {
            *n.entry(cells(f)[k]).or_default() += usize::from(passes(f, picked, Some(k)));
        }
        for p in picked.get(k).into_iter().flatten() {
            n.entry(p).or_default();
        }
        let mut values: Vec<(String, usize)> = n.into_iter().filter(|(v, c)| *c > 0 || picked.get(k).is_some_and(|p| p.contains(*v))).map(|(v, c)| (v.to_string(), c)).collect();
        values.sort_by(|a, b| by_value(&a.0, &b.0));
        if values.len() > 1 || picked.get(k).is_some_and(|p| !p.is_empty()) {
            out.push(Facet { column: k, title, values });
        }
    }
    out
}

/// Two cells of a column by their numbers ("57 mΩ" before "0.1 Ω"), texts after numbers, "—" last.
pub fn by_value(a: &str, b: &str) -> std::cmp::Ordering {
    let key = |t: &str| {
        let t = t.trim_start_matches("約 ").trim_start_matches('φ');
        (t == NO_NUMBER, si(t).is_none(), si(t).unwrap_or(0.0))
    };
    let (x, y) = (key(a), key(b));
    (x.0, x.1).cmp(&(y.0, y.1)).then(x.2.total_cmp(&y.2)).then_with(|| a.cmp(b))
}

fn family_of(name: &str) -> Option<&'static str> {
    crate::drumfam::member(name).map(|(f, _)| f.series.as_str()).or_else(|| crate::capfamily::member(name).map(|(f, _)| f.series.as_str()))
}

// ---------------------------------------------------------------- reading a part

/// The makers by the site of the part's data sheet.
const SITES: &[(&str, &str)] = &[
    ("onsemi.", "onsemi"),
    ("vishay.", "Vishay"),
    ("diodes.", "Diodes Inc."),
    ("bourns.", "Bourns"),
    ("nichicon.", "ニチコン"),
    ("tdk.", "TDK"),
    ("analog.", "Analog Devices"),
    ("murata.", "村田製作所"),
    ("ti.com", "TI"),
    ("infineon.", "Infineon"),
    ("yageogroup.", "KEMET"),
    ("rubycon.", "ルビコン"),
    ("panasonic.", "Panasonic"),
    ("holtek.", "Holtek"),
    ("st.com", "ST"),
    ("aosmd.", "Alpha & Omega"),
    ("xlsemi.", "XLSEMI"),
    ("advanced-monolithic.", "AMS"),
    ("rohm.", "ROHM"),
    ("microchip.", "Microchip"),
    ("we-online.", "Würth"),
    ("monolithicpower.", "MPS"),
    ("toshiba.", "東芝"),
    ("nexperia.", "Nexperia"),
    ("rectron.", "Rectron"),
    ("belfuse.", "Bel Fuse"),
    ("panjit.", "PANJIT"),
];

fn maker_of(d: &PartDef) -> String {
    let family = crate::drumfam::member(&d.name).map(|(f, _)| f.maker.as_str()).or_else(|| crate::capfamily::member(&d.name).map(|(f, _)| f.maker.as_str()));
    let site = d.datasheet.split("//").nth(1).and_then(|u| u.split('/').next()).unwrap_or("");
    let name = family.or_else(|| SITES.iter().find(|(s, _)| site.contains(s)).map(|(_, m)| *m)).unwrap_or("そのほか");
    // (a maker is one entry, whichever way its table writes it)
    match name {
        "Murata" => "村田製作所",
        "Nichicon" => "ニチコン",
        "Rubycon" => "ルビコン",
        "STMicroelectronics" => "ST",
        "Texas Instruments" => "TI",
        n if n.starts_with("Advanced Monolithic") => "AMS",
        n if n.starts_with("Analog Devices") => "Analog Devices",
        n => n,
    }
    .to_string()
}

/// The package in short: the family's size, else the footprint's name without its kind and its pitch ("D_DO-41_P10.16" is "DO-41").
fn size_of(d: &PartDef) -> String {
    if let Some((f, _)) = crate::drumfam::member(&d.name) {
        return f.size.clone();
    }
    if let Some((_, m)) = crate::capfamily::member(&d.name) {
        return m.size.clone();
    }
    let name = d.footprint_name();
    let short = ["D_", "L_", "CP_", "C_"].iter().find_map(|p| name.strip_prefix(p)).unwrap_or(&name);
    match short.split_once('_') {
        // ("SOT-23_MOS", "SOT-223_NDT3055L"; not "Radial_D5")
        Some((package, _)) if package.contains(|c: char| c.is_ascii_digit()) => package.to_string(),
        _ => short.split("_P").next().unwrap_or(short).to_string(),
    }
}

fn found(d: &PartDef, cells: Vec<String>, caution: Option<String>, score: f64) -> Found {
    Found { name: d.name.clone(), maker: maker_of(d), size: size_of(d), cells, caution, score }
}

fn tables() -> &'static HashMap<String, Vec<Check>> {
    static T: OnceLock<HashMap<String, Vec<Check>>> = OnceLock::new();
    T.get_or_init(|| crate::tables::all().into_iter().collect())
}

fn limits(name: &str) -> impl Iterator<Item = &'static Limit> {
    tables().get(name).into_iter().flatten().filter(|c| !c.below).map(|c| &c.limit)
}

/// "10u", "4.7n", "1000µ ESR=0.05", "−15V": the number with its prefix.
pub fn si(text: &str) -> Option<f64> {
    let t = text.trim().replace('−', "-");
    let end = t.char_indices().find(|(i, c)| !(c.is_ascii_digit() || *c == '.' || (*i == 0 && *c == '-'))).map_or(t.len(), |(i, _)| i);
    let v: f64 = t[..end].parse().ok()?;
    let k = match t[end..].trim_start().chars().next() {
        Some('p') => 1e-12,
        Some('n') => 1e-9,
        Some('u' | 'µ' | 'μ') => 1e-6,
        Some('m') => 1e-3,
        Some('k') => 1e3,
        Some('M') => 1e6,
        _ => 1.0,
    };
    Some(v * k)
}

/// The rating rows whose name holds `what`: (value, condition).
fn rows<'a>(d: &'a PartDef, what: &'a str) -> impl Iterator<Item = (&'a str, &'a str)> {
    d.ratings.iter().flat_map(|r| &r.rows).filter(move |r| r.name.contains(what)).map(|r| (r.value.as_str(), r.condition.as_str()))
}

/// The guaranteed value of a cell that gives several ("6.5mΩ (typ)・8.7mΩ (最大)"): the maximum, else the first.
fn worst(cell: &str) -> Option<f64> {
    let parts: Vec<&str> = cell.split(['、', '・']).collect();
    si(parts.iter().find(|p| p.contains("最大")).or(parts.first())?)
}

/// The number after `name` in a condition ("VGS = −10 V、ID = −4.3 A"), without its sign.
fn at(condition: &str, name: &str) -> Option<f64> {
    si(condition.split(name).nth(1)?.trim_start().strip_prefix('=')?).map(f64::abs)
}

fn v_max(d: &PartDef) -> Option<f64> {
    d.ratings.as_ref()?.v_max
}

fn i_max(d: &PartDef) -> Option<f64> {
    d.ratings.as_ref()?.i_max
}

fn model_has(d: &PartDef, word: &str) -> bool {
    d.sim.as_ref().is_some_and(|s| s.text.contains(word))
}

fn mounted(d: &PartDef, m: Mount) -> bool {
    m == Mount::Any || d.footprint().is_ok_and(|f| f.pads.iter().any(|p| p.drill.is_some()) == (m == Mount::Leaded))
}

// ---------------------------------------------------------------- words and scores

/// Three significant figures with a prefix: "2.2 mΩ", "100 µH".
pub fn eng(v: f64, unit: &str) -> String {
    if v.is_nan() {
        return NO_NUMBER.into();
    }
    let a = v.abs();
    let (k, p) = match a {
        0.0 => (1.0, ""),
        // volts and an I²t read better as they are: "0.5 V", "0.03 A²s"
        a if (unit == "V" && a >= 0.1) || unit == "A²s" => (1.0, ""),
        a if a < 0.9995e-9 => (1e12, "p"),
        a if a < 0.9995e-6 => (1e9, "n"),
        a if a < 0.9995e-3 => (1e6, "µ"),
        a if a < 0.9995 => (1e3, "m"),
        _ => (1.0, ""),
    };
    let x = v * k;
    let digits = if x == 0.0 { 0 } else { (2 - x.abs().log10().floor() as i32).max(0) as usize };
    let s = format!("{x:.digits$}");
    let s = if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.') } else { &s };
    format!("{s} {p}{unit}")
}

/// How far a value is from the one asked, as a logarithm (0: just that, or nothing asked).
fn off(has: f64, need: f64) -> f64 {
    let x = (has / need).ln();
    if x.is_finite() { x } else { 0.0 }
}

/// `off` of a value that must be larger, with too little margin (under a quarter) put behind everything else.
fn over(has: f64, need: f64) -> f64 {
    off(has, need) + if has < 1.249 * need { 2.0 } else { 0.0 }
}

const NO_NUMBER: &str = "—";

fn cell(v: Option<f64>, unit: &str) -> String {
    v.map_or(NO_NUMBER.into(), |v| eng(v, unit))
}

/// The first caution whose condition holds.
fn first_of(list: &[(bool, &str)]) -> Option<String> {
    list.iter().find(|(on, _)| *on).map(|(_, t)| t.to_string())
}

/// The heat of a part in free air: the temperature rise, what to say of it, and how far it puts the part back.
fn heat(d: &PartDef, watts: f64) -> (String, Option<String>, f64) {
    if watts.is_nan() {
        return (NO_NUMBER.into(), None, 0.0);
    }
    let r = d.ratings.as_ref();
    let own = r.and_then(|r| r.theta_ja);
    // (without a θ of its own: what the package's usual power says, as the self-heating analysis guesses it)
    let Some(theta) = own.or_else(|| sch_core::package_power::package_power_limit(&d.footprint_name()).map(|p| 85.0 / p)) else { return (NO_NUMBER.into(), None, 1.0) };
    let rise = theta * watts;
    let room = r.and_then(|r| r.t_max).unwrap_or(150.0) - 25.0;
    let (over, warm) = (rise > room, rise > 0.6 * room);
    let caution = first_of(&[(over, "放熱板か広い銅箔がないと、最高温度を超えます"), (warm, "かなり熱くなります。放熱板を付けるか、銅箔を広く取ります")]);
    let text = if rise < 1.0 { "1 ℃ 未満".into() } else { format!("約 {rise:.0} ℃{}", if own.is_none() { " (目安)" } else { "" }) };
    (text, caution, if over { 4.0 } else if warm { 1.0 } else { 0.0 })
}

/// A time as people say it.
fn time(t: f64) -> String {
    match t {
        t if t >= 10.0 => format!("約 {t:.0} 秒"),
        t if t >= 1.0 => format!("約 {t:.1} 秒"),
        t if t >= 0.01 => format!("約 {:.0} ms", t * 1e3),
        t => format!("約 {}", eng(t, "s")),
    }
}

// ---------------------------------------------------------------- the kinds

fn coils(n: &Need, lib: &[PartDef]) -> Answer {
    let (l, i) = (n.asked(0), n.asked(1));
    let peak = n.get(2).unwrap_or(i).max(i);
    let mut a = Answer::default();
    for d in lib.iter().filter(|d| d.category == "コイル") {
        let rf = d.description.contains("高周波用");
        if (n.pick == 1 && rf) || (n.pick == 2 && !rf) {
            continue;
        }
        let Some(has) = d.value.as_deref().and_then(si).filter(|h| off(*h, l).abs() < 1.21f64.ln()) else { continue };
        let Some(c) = d.ratings.as_ref().and_then(|r| r.coil.as_ref()) else {
            a.unknown += 1;
            continue;
        };
        let (rms, sat) = (c.i_rms, c.i_sat);
        if rms.or(sat).is_none_or(|x| x < i) || sat.is_some_and(|s| s < peak) || !mounted(d, n.mount) {
            continue;
        }
        let caution = first_of(&[
            (sat.is_none() && !rf, "飽和電流が表にありません。電流の山がある所では、余裕を大きく取ります"),
            (sat.is_some_and(|s| s < 1.249 * peak), "飽和電流の余裕が少ないです"),
            (rms.is_some_and(|r| r < 1.249 * i), "定格電流の余裕が少ないです"),
        ]);
        let dcr = rows(d, "DCR").next().and_then(|(v, _)| worst(v));
        let score = 6.0 * off(has, l).abs() + over(rms.or(sat).unwrap_or(i), i) + sat.map_or(1.0, |s| 0.3 * over(s, peak));
        a.found.push(found(d, vec![eng(has, "H"), cell(rms, "A"), cell(sat, "A"), cell(dcr, "Ω")], caution, score));
    }
    a
}

fn caps(n: &Need, lib: &[PartDef]) -> Answer {
    let (c, v) = (n.asked(0), n.asked(1));
    let kinds = ["", "積層セラミック", "電解", "タンタル", "フィルム", "高分子"];
    let mut a = Answer::default();
    for d in lib.iter().filter(|d| d.category == "コンデンサ") {
        let (has, volts, what) = match crate::capfamily::member(&d.name) {
            Some((f, m)) => (Some(m.cap_uf * 1e-6), Some(m.volts), f.kind),
            None => (d.value.as_deref().and_then(si), v_max(d), kinds[1..].iter().find(|k| d.description.contains(**k)).copied().unwrap_or(NO_NUMBER)),
        };
        if n.pick > 0 && Some(&what) != kinds.get(n.pick) {
            continue;
        }
        let Some(has) = has.filter(|h| c.is_nan() || (0.795 * c..=2.05 * c).contains(h)) else { continue };
        let ripple = d.ratings.as_ref().and_then(|r| r.ripple.as_ref()).map(|r| r.i_rms);
        let Some(volts) = volts.filter(|_| n.get(2).is_none() || ripple.is_some()) else {
            a.unknown += 1;
            continue;
        };
        if volts < v || n.get(2).is_some_and(|need| ripple.is_some_and(|r| r < need)) || !mounted(d, n.mount) {
            continue;
        }
        let tight = what == "タンタル" && volts < 2.0 * v;
        let caution = first_of(&[
            (tight, "タンタルは、かかる電圧の 2 倍の耐圧にすると安全です"),
            (volts < 1.249 * v, "耐圧の余裕が少ないです"),
            (what == "積層セラミック" && volts < 2.0 * v && has >= 0.9e-6, "直流の電圧がかかると、容量が書いてある値より減ります"),
        ]);
        let score = 3.0 * off(has, c).abs() + 0.5 * over(volts, v) + if tight { 1.5 } else { 0.0 };
        a.found.push(found(d, vec![eng(has, "F"), eng(volts, "V"), what.to_string(), cell(ripple, "A")], caution, score));
    }
    a
}

fn fuses(n: &Need, lib: &[PartDef]) -> Answer {
    let (i, v, surge, fault) = (n.asked(0), n.asked(1), n.get(2), n.get(3));
    let parts: HashMap<&str, &PartDef> = lib.iter().filter(|d| d.category == "保護").map(|d| (d.name.as_str(), d)).collect();
    let usable = |name: &str| parts.get(name).copied().filter(|d| mounted(d, n.mount));
    let mut a = Answer::default();
    if n.pick == 1 {
        for s in crate::ptc::Series::bundled() {
            for r in &s.rows {
                if r.hold < i || r.vmax < v || fault.is_some_and(|x| r.trip > x) {
                    continue;
                }
                let Some(d) = usable(&r.part) else { continue };
                // (warm surroundings take a third of the hold current)
                let caution = first_of(&[
                    (fault.is_some_and(|x| r.imax < x), "この過電流は、切れるときに耐えられる最大の電流を超えます"),
                    (r.hold < 1.5 * i, "周りが暑いと保持電流が 2/3 ほどに下がり、ふだんの電流で切れることがあります"),
                ]);
                let score = off(r.hold, i) + if caution.is_some() { 2.0 } else { 0.0 } + 0.2 * off(r.vmax, v);
                a.found.push(found(d, vec![eng(r.hold, "A"), eng(r.vmax, "V"), "戻る".into(), NO_NUMBER.into(), format!("{} 以上で", eng(r.trip, "A"))], caution, score));
            }
        }
        return a;
    }
    for s in crate::fuse::Series::bundled() {
        for r in &s.rows {
            if r.amps * 0.75 < i * 0.999 || r.volts < v || surge.is_some_and(|x| r.i2t < 2.5 * x) {
                continue;
            }
            let Some(d) = usable(&r.part) else { continue };
            let mut melts = NO_NUMBER.to_string();
            if let Some(x) = fault {
                let Some(t) = crate::fuse::stages(r).ok().and_then(|st| crate::fuse::melts_in(&st, x)).filter(|t| *t < 60.0) else { continue };
                melts = time(t);
            }
            let caution = fault.filter(|x| *x > r.breaking).map(|_| format!("遮断容量 {} より大きい電流は、安全に切れません", eng(r.breaking, "A")));
            let score = off(r.amps * 0.75, i) + 0.1 * off(r.volts, v) + if caution.is_some() { 2.0 } else { 0.0 };
            a.found.push(found(d, vec![eng(r.amps, "A"), eng(r.volts, "V"), if s.slow { "遅延形" } else { "速断形" }.into(), eng(r.i2t, "A²s"), melts], caution, score));
        }
    }
    a
}

/// The guaranteed on resistance at a gate voltage of `vgs` or less: (Ω, the voltage it is given at), at the highest such voltage.
fn on_resistance(d: &PartDef, vgs: f64) -> Option<(f64, f64)> {
    let table = limits(&d.name).filter_map(|l| if let Limit::Rds { max, vgs, .. } = l { Some((*max, *vgs)) } else { None });
    let cells = rows(d, "オン抵抗").filter_map(|(v, c)| Some((worst(v)?, at(c, "VGS")?)));
    table.chain(cells).filter(|(_, g)| *g <= vgs * 1.001).max_by(|x, y| x.1.total_cmp(&y.1).then(y.0.total_cmp(&x.0)))
}

fn mosfets(n: &Need, lib: &[PartDef]) -> Answer {
    let (v, i, gate) = (n.asked(0), n.asked(1), n.asked(2));
    let mut a = Answer::default();
    for d in lib.iter().filter(|d| d.category == "MOSFET" && model_has(d, "PMOS") == (n.pick == 1)) {
        let (Some(vm), Some(im), Some(_)) = (v_max(d), i_max(d), on_resistance(d, f64::INFINITY)) else {
            a.unknown += 1;
            continue;
        };
        if vm < v || im < i || !mounted(d, n.mount) {
            continue;
        }
        let Some((r, at)) = on_resistance(d, if gate.is_nan() { f64::INFINITY } else { gate }) else { continue };
        // hot, the on resistance is half as high again
        let loss = i * i * r * 1.5;
        let (rise, hot, worse) = heat(d, loss);
        let caution = hot.or_else(|| first_of(&[(vm < 1.249 * v, "電圧の余裕が少ないです。コイルやモーターでは、切った瞬間に電圧がはね上がります"), (im < 1.249 * i, "電流の余裕が少ないです")]));
        let score = 0.6 * over(vm, v) + 0.3 * over(im, i) + worse;
        a.found.push(found(d, vec![eng(vm, "V"), eng(im, "A"), eng(r, "Ω"), eng(at, "V"), eng(loss, "W"), rise], caution, score));
    }
    a
}

fn transistors(n: &Need, lib: &[PartDef]) -> Answer {
    let (v, i) = (n.asked(0), n.asked(1));
    let mut a = Answer::default();
    for d in lib.iter().filter(|d| d.category == "トランジスタ" && model_has(d, "PNP") == (n.pick == 1)) {
        let table = limits(&d.name).filter_map(|l| if let Limit::Hfe { min, .. } = l { Some(*min) } else { None }).reduce(f64::max);
        let hfe = table.or_else(|| rows(d, "hFE").next().and_then(|(t, _)| si(t)));
        let (Some(vm), Some(im), true) = (v_max(d), i_max(d), n.get(2).is_none() || hfe.is_some()) else {
            a.unknown += 1;
            continue;
        };
        if vm < v || im < i || n.get(2).is_some_and(|need| hfe.is_some_and(|h| h < need)) || !mounted(d, n.mount) {
            continue;
        }
        let caution = first_of(&[(im < 1.249 * i, "最大電流の余裕が少ないです"), (vm < 1.249 * v, "電圧の余裕が少ないです")]);
        let p = d.ratings.as_ref().and_then(|r| r.p_max);
        let score = 0.5 * over(vm, v) + 0.6 * over(im, i);
        a.found.push(found(d, vec![eng(vm, "V"), eng(im, "A"), hfe.map_or(NO_NUMBER.into(), |h| format!("{h:.0} 以上")), cell(p, "W")], caution, score));
    }
    a
}

fn diodes(n: &Need, lib: &[PartDef]) -> Answer {
    let (v, i) = (n.asked(0), n.asked(1));
    let mut a = Answer::default();
    for d in lib {
        let schottky = d.category == "ショットキー";
        let kind = schottky || matches!(d.category.as_str(), "整流ダイオード" | "スイッチングダイオード");
        // (a bridge is another part)
        if !kind || d.pins.len() > 3 || (n.pick == 1 && !schottky) || (n.pick == 2 && schottky) {
            continue;
        }
        let (Some(vm), Some(im)) = (v_max(d), i_max(d)) else {
            a.unknown += 1;
            continue;
        };
        if vm < v || im < i || !mounted(d, n.mount) {
            continue;
        }
        let vf = limits(&d.name).filter_map(|l| if let Limit::Vf { max, at } = l { Some((*max, *at)) } else { None }).max_by(|x, y| x.1.total_cmp(&y.1));
        let vf = vf.map(|(m, at)| format!("{} 以下 ({})", eng(m, "V"), eng(at, "A"))).or_else(|| rows(d, "順方向電圧").next().map(|(t, _)| t.to_string()));
        let trr = rows(d, "逆回復").next().map_or(if schottky { "ほとんど無い" } else { NO_NUMBER }, |(t, _)| t);
        let caution = first_of(&[(im < 1.249 * i, "電流の余裕が少ないです"), (vm < 1.249 * v, "逆電圧の余裕が少ないです")]);
        let score = 0.4 * over(vm, v) + 0.8 * over(im, i);
        a.found.push(found(d, vec![eng(vm, "V"), eng(im, "A"), vf.unwrap_or(NO_NUMBER.into()), trr.to_string()], caution, score));
    }
    a
}

fn zeners(n: &Need, lib: &[PartDef]) -> Answer {
    let (v, p) = (n.asked(0), n.asked(1));
    let mut a = Answer::default();
    for d in lib.iter().filter(|d| d.category == "ツェナー") {
        let vz = limits(&d.name).find_map(|l| if let Limit::Vz { min, max: Some(max), at } = l { Some((*min, *max, *at)) } else { None });
        let (Some((lo, hi, at)), Some(pm)) = (vz, d.ratings.as_ref().and_then(|r| r.p_max)) else {
            a.unknown += 1;
            continue;
        };
        let mid = (lo + hi) / 2.0;
        if (mid / v - 1.0).abs() > 0.1 || pm < p || !mounted(d, n.mount) {
            continue;
        }
        let tight = pm < 2.0 * p;
        let caution = first_of(&[(tight, "許容損失は、足や銅箔が冷えているときの値です。2 倍の余裕があると安心です")]);
        let score = 8.0 * off(mid, v).abs() + 0.5 * off(pm, p) + if tight { 1.5 } else { 0.0 };
        let volts = |x: f64| crate::fit::num::g(x, 4);
        a.found.push(found(d, vec![format!("{}〜{} V", volts(lo), volts(hi)), eng(at, "A"), eng(pm, "W")], caution, score));
    }
    a
}

fn tvses(n: &Need, lib: &[PartDef]) -> Answer {
    let v = n.asked(0);
    let mut a = Answer::default();
    for d in lib.iter().filter(|d| d.category == "保護") {
        let Some((vc, ipp)) = limits(&d.name).find_map(|l| if let Limit::Clamp { max, at } = l { Some((*max, *at)) } else { None }) else { continue };
        if tables()[&d.name].iter().any(|c| c.below) != (n.pick == 1) {
            continue;
        }
        let Some(stand) = limits(&d.name).find_map(|l| if let Limit::Ir { vr, .. } = l { Some(*vr) } else { None }) else {
            a.unknown += 1;
            continue;
        };
        if stand < v || n.get(1).is_some_and(|m| vc > m) || !mounted(d, n.mount) {
            continue;
        }
        let score = 4.0 * off(stand, v) + 0.5 * off(vc, v) - 0.05 * (vc * ipp).ln();
        a.found.push(found(d, vec![eng(stand, "V"), eng(vc, "V"), eng(ipp, "A")], None, score));
    }
    a
}

/// The output voltage of a regulator that has one of its own ("5V ±4%", "4.8〜5.2 V", "−15V ±4%"); None for one set by resistors.
fn fixed_output(d: &PartDef) -> Option<f64> {
    let text = rows(d, "出力電圧").next().map(|(t, _)| t);
    if text.is_some_and(|t| t.contains("ADJ")) {
        return None;
    }
    let cell = text.and_then(|t| {
        let v: Vec<f64> = t.split(['(', '±']).next()?.split('〜').filter_map(si).collect();
        (!v.is_empty()).then(|| v.iter().sum::<f64>() / v.len() as f64)
    });
    cell.or_else(|| limits(&d.name).find_map(|l| if let Limit::Vout { min, max, .. } = l { Some((min + max) / 2.0) } else { None }))
}

fn regulators(n: &Need, lib: &[PartDef]) -> Answer {
    let (vin, vout, i) = (n.asked(0), n.asked(1), n.asked(2));
    let mut a = Answer::default();
    for d in lib.iter().filter(|d| d.category == "レギュレータ") {
        let Some(v) = fixed_output(d).filter(|v| vout.is_nan() || (v / vout - 1.0).abs() < 0.03) else { continue };
        let buck = d.description.contains("降圧");
        if (n.pick == 1 && buck) || (n.pick == 2 && !buck) {
            continue;
        }
        let (Some(vm), Some(im)) = (v_max(d), i_max(d)) else {
            a.unknown += 1;
            continue;
        };
        let drop = limits(&d.name).filter_map(|l| if let Limit::Dropout { max, .. } = l { Some(*max) } else { None }).reduce(f64::max).unwrap_or(if buck { 0.15 * vout } else { 0.0 });
        if vm < vin || im < i || vin < vout + drop || !mounted(d, n.mount) {
            continue;
        }
        // (a buck converter turns a tenth or so of what it passes on into heat, half of it in the IC)
        let watts = if buck { 0.12 * vout * i } else { (vin - v) * i };
        let (rise, hot, worse) = heat(d, watts);
        let caution = hot.or_else(|| first_of(&[(vm < 1.1 * vin, "入力の最大電圧の余裕が少ないです"), (im < 1.249 * i, "電流の余裕が少ないです")]));
        let score = 0.3 * over(vm, vin) + 0.5 * over(im, i) + worse;
        a.found.push(found(d, vec![eng(v, "V"), eng(vm, "V"), eng(im, "A"), if buck && !watts.is_nan() { format!("約 {}", eng(watts, "W")) } else { eng(watts, "W") }, rise], caution, score));
    }
    a
}

#[cfg(test)]
mod tests {
    use super::*;

    fn library() -> &'static [PartDef] {
        static LIB: OnceLock<Vec<PartDef>> = OnceLock::new();
        LIB.get_or_init(|| {
            let mut seen = std::collections::HashSet::new();
            let files = crate::EXAMPLES.iter().filter_map(|(_, t)| serde_json::from_str::<PartDef>(t).ok());
            files.chain(crate::sources::SOURCES.iter().filter(|s| s.name != "series").flat_map(|s| (s.parts)().iter().cloned())).filter(|p| seen.insert(p.name.clone())).collect()
        })
    }

    /// The answer for the fields' values in order (0: left empty).
    fn ask(id: &str, values: &[f64], pick: usize, mount: Mount) -> Answer {
        let k = kind(id).unwrap();
        let mut v: Vec<Option<f64>> = values.iter().map(|x| (*x != 0.0).then_some(*x)).collect();
        v.resize(k.fields.len(), None);
        let a = find(k, &Need { values: v, pick, mount }, library()).unwrap();
        Answer { found: one_per_series(a.found.iter().collect()).into_iter().cloned().collect(), unknown: a.unknown }
    }

    /// Nothing asked: everything there is, whole, in some order.
    fn everything(id: &str, pick: usize) -> Vec<Found> {
        find(kind(id).unwrap(), &Need { pick, ..Default::default() }, library()).unwrap().found
    }

    #[test]
    fn every_kind_answers_its_example_with_whole_rows() {
        for k in KINDS {
            let values: Vec<f64> = k.fields.iter().map(|f| si(f.example).unwrap_or(0.0)).collect();
            for pick in 0..k.picks.len().max(1) {
                let a = ask(k.id, &values, pick, Mount::Any);
                eprintln!("== {} {} ({} found, {} unknown)", k.name, k.picks.get(pick).unwrap_or(&""), a.found.len(), a.unknown);
                for f in a.found.iter().take(6) {
                    eprintln!("   {} {:?} {:.2} {}", f.name, f.cells, f.score, f.caution.as_deref().unwrap_or(""));
                }
                // (no radio frequency coil has 100 µH, no ceramic or film capacitor 100 µF)
                assert!(!a.found.is_empty() || [("coil", 2), ("cap", 1), ("cap", 4)].contains(&(k.id, pick)), "{} {pick}", k.id);
                assert!(a.found.iter().all(|f| f.cells.len() == k.columns.len()), "{}", k.id);
                assert!(a.found.windows(2).all(|w| w[0].score <= w[1].score));
                let mut names = std::collections::HashSet::new();
                assert!(a.found.iter().all(|f| names.insert(&f.name) && library().iter().any(|d| d.name == f.name)), "{}", k.id);
            }
        }
    }

    fn first(a: &Answer) -> &Found {
        a.found.first().expect("a part")
    }

    #[test]
    fn a_coil_carries_its_current_and_its_peak() {
        let a = ask("coil", &[100e-6, 1.0], 0, Mount::Leaded);
        assert!(a.found.iter().any(|f| f.name == "RLB0914-101KL") && a.found.iter().all(|f| f.name.starts_with("RLB")), "{a:?}");
        // a 2 A peak saturates the RLB0912 (1.2 A) and not the RLB0914 (2.1 A, too little margin)
        let a = ask("coil", &[100e-6, 1.0, 2.0], 0, Mount::Leaded);
        assert!(!a.found.iter().any(|f| f.name.starts_with("RLB0912")));
        assert_eq!(a.found.iter().find(|f| f.name == "RLB0914-101KL").unwrap().caution.as_deref(), Some("飽和電流の余裕が少ないです"));
        assert_eq!(first(&ask("coil", &[10e-9, 0.2], 2, Mount::Any)).cells[0], "10 nH");
    }

    #[test]
    fn a_fuse_carries_the_load_stands_the_inrush_and_blows_in_time() {
        // 1.5 A, 12 V, an inrush of 0.48 A²s, a fault of 10 A: a 2 A time-lag tube, no 2 A chip (their I²t is under 1.2)
        let a = ask("fuse", &[1.5, 12.0, 0.48, 10.0], 0, Mount::Any);
        assert!(a.found.iter().any(|f| f.name == "5ST2-R") && !a.found.iter().any(|f| f.name == "SF-1206F200-2"), "{a:?}");
        // without the inrush the chip does too, and blows within milliseconds
        let b = ask("fuse", &[1.5, 12.0, 0.0, 10.0], 0, Mount::Smd);
        let chip = b.found.iter().find(|f| f.name == "SF-1206F200-2").unwrap();
        assert!(chip.cells[4].ends_with("ms"), "{chip:?}");
        // above what it may break: said, and put last
        let c = ask("fuse", &[1.5, 12.0, 0.0, 100.0], 0, Mount::Smd);
        assert!(c.found.iter().all(|f| f.caution.as_ref().is_some_and(|t| t.starts_with("遮断容量"))), "{c:?}");
        assert!(ask("fuse", &[0.5, 5.0], 1, Mount::Any).found.iter().all(|f| f.cells[4].contains("以上で")));
    }

    #[test]
    fn a_mosfet_is_asked_what_its_gate_gets() {
        // 24 V, 3 A from a 3.3 V pin: none whose on resistance is only given at 10 V
        let low = ask("mosfet", &[24.0, 3.0, 3.3], 0, Mount::Any);
        assert!(!low.found.is_empty() && !low.found.iter().any(|f| f.name == "IRF540N" || f.name == "IRLB3034"), "{low:?}");
        let ten = ask("mosfet", &[24.0, 3.0, 10.0], 0, Mount::Leaded);
        assert!(ten.found.iter().any(|f| f.name == "IRF540N"));
        // the P channel ones by magnitude
        assert!(ask("mosfet", &[24.0, 20.0, 10.0], 1, Mount::Leaded).found.iter().any(|f| f.name == "IRF4905"));
    }

    #[test]
    fn a_regulator_that_would_cook_comes_after_a_cool_one() {
        // 12 V to 5 V at 0.5 A is 3.5 W for a linear one
        let a = ask("regulator", &[12.0, 5.0, 0.5], 0, Mount::Any);
        let hot = a.found.iter().position(|f| f.name == "AMS1117-5.0").unwrap();
        let cool = a.found.iter().position(|f| f.name == "AP63205WU").unwrap();
        assert!(cool < hot && a.found[hot].caution.as_ref().is_some_and(|c| c.contains("最高温度")), "{a:?}");
        assert!(!a.found.iter().any(|f| f.name.contains("ADJ")));
        // too little voltage for its dropout
        assert!(!ask("regulator", &[5.5, 5.0, 0.5], 1, Mount::Any).found.iter().any(|f| f.name == "LM7805"));
    }

    /// An empty condition leaves nothing out, and what is found is narrowed by its columns: the counts of a column are what a click
    /// on the value leaves, several values of one column add up, and columns cut each other down.
    #[test]
    fn everything_can_be_narrowed_by_its_columns() {
        for k in KINDS {
            let all = everything(k.id, 0);
            assert!(all.len() > 8, "{}: {}", k.id, all.len());
            assert!(all.iter().all(|f| f.score.is_finite() && cells(f).len() == columns(k).len() && !f.maker.is_empty()), "{}", k.id);
            assert!(all.iter().filter(|f| f.maker == "そのほか").count() * 5 < all.len(), "{}: {:?}", k.id, all.iter().filter(|f| f.maker == "そのほか").map(|f| &f.name).collect::<Vec<_>>());
            let mut picked: Picked = vec![Default::default(); columns(k).len()];
            let f = facets(k, &all, &picked);
            assert!(!f.is_empty() && f.iter().all(|x| x.values.iter().map(|v| v.1).sum::<usize>() == all.len()), "{}", k.id);
            for x in &f {
                let (v, n) = x.values.last().unwrap();
                picked[x.column].insert(v.clone());
                assert_eq!(narrow(&all, &picked).len(), *n, "{} {} {v}", k.id, x.title);
                picked[x.column].clear();
            }
        }
        let all = everything("mosfet", 0);
        let k = kind("mosfet").unwrap();
        let col = |t: &str| columns(k).iter().position(|c| *c == t).unwrap();
        let mut picked: Picked = vec![Default::default(); columns(k).len()];
        picked[col("最大電圧")].extend(["30 V".to_string(), "40 V".to_string()]);
        picked[col("大きさ")].insert("TO-220-3".into());
        let names: Vec<&str> = narrow(&all, &picked).iter().map(|f| f.name.as_str()).collect();
        assert!(names.contains(&"IRLB8743") && names.contains(&"IRF1404") && !names.contains(&"IRF540N"), "{names:?}");
        // the voltages' own list still offers the others, with this package
        let volts = facets(k, &all, &picked).into_iter().find(|f| f.title == "最大電圧").unwrap();
        assert!(volts.values.iter().any(|(v, n)| v == "100 V" && *n >= 4), "{volts:?}");
        let order: Vec<f64> = volts.values.iter().filter_map(|(v, _)| si(v)).collect();
        assert!(order.windows(2).all(|w| w[0] < w[1]));
        assert_eq!([by_value("57 mΩ", "0.1 Ω"), by_value("—", "3 A"), by_value("φ5 × 11", "φ10 × 12.5")], [std::cmp::Ordering::Less, std::cmp::Ordering::Greater, std::cmp::Ordering::Less]);
    }

    #[test]
    fn what_is_missing_or_wrong_is_said() {
        let k = kind("coil").unwrap();
        let e = |v: Vec<Option<f64>>| find(k, &Need { values: v, ..Default::default() }, library()).unwrap_err();
        assert!(e(vec![Some(1e-4), Some(-1.0)]).contains("流す電流"));
        assert_eq!((si("4.7µ"), si("1000u ESR=0.05"), si("−15V ±4%"), worst("6.5mΩ (typ)・8.7mΩ (最大)"), at("VGS = −10 V、ID = −4.3 A", "VGS")), (Some(4.7e-6), Some(1e-3), Some(-15.0), Some(8.7e-3), Some(10.0)));
        assert_eq!((eng(0.494, "Ω").as_str(), eng(0.0303, "A²s").as_str(), eng(0.5, "V").as_str(), eng(1e-4, "H").as_str()), ("494 mΩ", "0.0303 A²s", "0.5 V", "100 µH"));
    }
}
