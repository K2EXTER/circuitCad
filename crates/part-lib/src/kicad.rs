//! Import of KiCad library files: symbols (`.kicad_sym`) and footprints (`.kicad_mod`) become a [`PartDef`].
//! The pins and pads are taken, and the symbol's drawing when our pin layout can put every pin where KiCad has it (`kicad_art`);
//! otherwise the shape of the symbol is the usual box.

use crate::{kicad_pad, PartDef, PinDef};
use pcb_core::package::{HoleSpec, PackageSpec, PadSpec};
use pcb_core::shape::Shape;
use sch_core::PinSide;

// ---------------------------------------------------------------- S-expressions

#[derive(Clone, Debug, PartialEq)]
pub enum Node {
    Atom(String),
    List(Vec<Node>),
}

impl Node {
    pub(crate) fn text(&self) -> Option<&str> {
        match self {
            Node::Atom(s) => Some(s),
            Node::List(_) => None,
        }
    }

    pub(crate) fn items(&self) -> &[Node] {
        match self {
            Node::List(v) => v,
            Node::Atom(_) => &[],
        }
    }

    /// The first element when it is an atom: `(pad ...)` -> "pad".
    pub(crate) fn head(&self) -> Option<&str> {
        self.items().first().and_then(|n| n.text())
    }

    pub(crate) fn find(&self, name: &str) -> Option<&Node> {
        self.items().iter().skip(1).find(|n| n.head() == Some(name))
    }

    pub(crate) fn find_all<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Node> {
        self.items().iter().skip(1).filter(move |n| n.head() == Some(name))
    }

    /// The `i`-th element after the head, as text.
    pub(crate) fn arg(&self, i: usize) -> Option<&str> {
        self.items().get(i + 1).and_then(|n| n.text())
    }

    pub(crate) fn num(&self, i: usize) -> Option<f64> {
        self.arg(i).and_then(|s| s.parse().ok())
    }
}

/// Parse one S-expression. Strings in double quotes become atoms without the quotes.
pub fn parse_sexpr(src: &str) -> Result<Node, String> {
    let chars: Vec<char> = src.chars().collect();
    let mut i = 0;
    let mut stack: Vec<Vec<Node>> = vec![];
    let mut root: Option<Node> = None;
    while i < chars.len() {
        let c = chars[i];
        match c {
            c if c.is_whitespace() => i += 1,
            '(' => {
                stack.push(vec![]);
                i += 1;
            }
            ')' => {
                let items = stack.pop().ok_or("カッコ ) が多すぎます。KiCad のファイルではないか、途中で壊れています")?;
                let node = Node::List(items);
                match stack.last_mut() {
                    Some(parent) => parent.push(node),
                    None => {
                        root = Some(node);
                        break;
                    }
                }
                i += 1;
            }
            _ => {
                let mut s = String::new();
                if c == '"' {
                    i += 1;
                    loop {
                        let Some(&ch) = chars.get(i) else { return Err("文字列の \" が閉じていません".into()) };
                        i += 1;
                        match ch {
                            '"' => break,
                            '\\' => {
                                let Some(&n) = chars.get(i) else { return Err("文字列の \" が閉じていません".into()) };
                                i += 1;
                                s.push(if n == 'n' { '\n' } else { n });
                            }
                            _ => s.push(ch),
                        }
                    }
                } else {
                    while i < chars.len() && !chars[i].is_whitespace() && chars[i] != '(' && chars[i] != ')' {
                        s.push(chars[i]);
                        i += 1;
                    }
                }
                stack.last_mut().ok_or("ファイルの先頭がカッコで始まっていません。KiCad のファイルではありません")?.push(Node::Atom(s));
            }
        }
    }
    if !stack.is_empty() {
        return Err("カッコ ( が閉じていません。ファイルが途中で切れている可能性があります".into());
    }
    root.ok_or_else(|| "中身が空です".into())
}

// ---------------------------------------------------------------- symbols

#[derive(Clone, Debug, PartialEq)]
pub struct KicadSymbol {
    pub name: String,
    /// Reference prefix without digits ("R", "U", ...).
    pub prefix: String,
    pub value: String,
    pub description: String,
    pub datasheet: String,
    /// Footprint the symbol asks for (`Library:Name`), if any.
    pub footprint: String,
    pub pins: Vec<PinDef>,
    /// Number of units (gates) the KiCad symbol has. Each pin keeps its unit (`PinDef::unit`, 候補 Q6): KiCad's units 1, 2 … are
    /// A, B …; the pins every unit shares (unit 0) and a unit of power pins only (the LM358's third) go to A.
    pub units: usize,
    /// The drawing and the pins as KiCad places them (unit 1), for `to_part` to fit our layout to (`kicad_art::fit`).
    pub drawing: Option<crate::kicad_art::Drawing>,
    /// The program the file is of ("KiCad", "EasyEDA"), as the part's category and description say it.
    pub source: &'static str,
    /// LCSC's number of the part ("C7950"), when the file has it (EasyEDA's do).
    pub lcsc: String,
}

/// `KicadSymbol::source` of KiCad's own files.
pub(crate) const KICAD: &str = "KiCad";

pub(crate) fn side_of(angle: f64) -> PinSide {
    // The angle is the direction from the connection point towards the body.
    match ((angle.rem_euclid(360.0) / 90.0).round() as i64) % 4 {
        0 => PinSide::Left,
        1 => PinSide::Bottom,
        2 => PinSide::Right,
        _ => PinSide::Top,
    }
}

/// A pin as read: (side, x, y, number, name, electrical type, KiCad's unit: 0 = in every unit).
type RawPin = (PinSide, f64, f64, String, String, Option<sch_core::PinKind>, u32);

/// KiCad's electrical type of a pin (`(pin power_in line …)`) as ours; None for "unspecified" and "free".
fn kicad_kind(t: &str) -> Option<sch_core::PinKind> {
    use sch_core::PinKind::*;
    Some(match t {
        "input" => Input,
        "output" => Output,
        "bidirectional" | "tri_state" => Bidir,
        "open_collector" | "open_emitter" => OpenDrain,
        "power_in" => PowerIn,
        "power_out" => PowerOut,
        "passive" => Passive,
        "no_connect" => Nc,
        _ => return None,
    })
}

fn collect_pins(sym: &Node, out: &mut Vec<RawPin>, unit: u32) {
    for n in sym.items().iter().skip(1) {
        match n.head() {
            Some("pin") => {
                let (Some(at), Some(num)) = (n.find("at"), n.find("number").and_then(|x| x.arg(0))) else { continue };
                let num = num.trim();
                if num.is_empty() || num == "~" {
                    continue;
                }
                let name = n.find("name").and_then(|x| x.arg(0)).unwrap_or("~");
                let name = if name == "~" || name.is_empty() { num } else { name };
                out.push((side_of(at.num(2).unwrap_or(0.0)), at.num(0).unwrap_or(0.0), at.num(1).unwrap_or(0.0), num.to_string(), name.to_string(), n.arg(0).and_then(kicad_kind), unit));
            }
            // "LM358_2_1": unit 2 of body style 1
            Some("symbol") => collect_pins(n, out, n.arg(0).and_then(|s| s.rsplit('_').nth(1)).and_then(|u| u.parse().ok()).unwrap_or(unit)),
            _ => {}
        }
    }
}

/// Our units of KiCad's (`KicadSymbol::units`): its units in order, a unit of power pins only and unit 0 (in every unit) to A.
fn unit_map(raw: &[RawPin]) -> std::collections::HashMap<u32, u8> {
    let mut units: Vec<u32> = raw.iter().map(|r| r.6).filter(|u| *u > 0).collect();
    units.sort_unstable();
    units.dedup();
    let power_only = |u: u32| raw.iter().filter(|r| r.6 == u).all(|r| matches!(r.5, Some(sch_core::PinKind::PowerIn | sch_core::PinKind::PowerOut)));
    let mut map = std::collections::HashMap::from([(0, 0)]);
    let mut next = 0u8;
    for u in units {
        if power_only(u) {
            map.insert(u, 0);
        } else {
            map.insert(u, next);
            next = next.saturating_add(1);
        }
    }
    map
}

/// Pins as (side, x, y, number, name): top to bottom on the left/right, left to right on the top/bottom, as the part file lists them.
/// A pin number that came twice (another unit of the same part) is kept once. Each pin keeps its unit (`unit_map`).
fn ordered_pins(raw: Vec<RawPin>) -> Vec<PinDef> {
    let units = unit_map(&raw);
    let mut seen = std::collections::HashSet::new();
    let mut v: Vec<_> = raw.into_iter().filter(|r| seen.insert(r.3.clone())).collect();
    v.sort_by(|a, b| {
        let rank = |s: PinSide| match s {
            PinSide::Left => 0,
            PinSide::Right => 1,
            PinSide::Top => 2,
            PinSide::Bottom => 3,
        };
        rank(a.0).cmp(&rank(b.0)).then_with(|| match a.0 {
            PinSide::Left | PinSide::Right => b.2.total_cmp(&a.2),
            _ => a.1.total_cmp(&b.1),
        })
    });
    v.into_iter().map(|(side, _, _, number, name, kind, u)| PinDef { unit: units.get(&u).copied().unwrap_or(0), number, name, side: Some(side), sim_only: false, gap: 0, kind }).collect()
}

fn prop<'a>(sym: &'a Node, key: &str) -> &'a str {
    sym.find_all("property").find(|p| p.arg(0) == Some(key)).and_then(|p| p.arg(1)).unwrap_or("")
}

pub(crate) fn symbol_of(all: &[&Node], sym: &Node, depth: usize) -> Option<KicadSymbol> {
    let name = sym.arg(0)?.to_string();
    // `(extends "Parent")`: the pins live in the parent, the properties here.
    let parent = sym.find("extends").and_then(|e| e.arg(0)).filter(|_| depth < 8);
    let mut raw = vec![];
    collect_pins(sym, &mut raw, 0);
    let mut parent_sym = None;
    if raw.is_empty()
        && let Some(p) = parent
        && let Some(pn) = all.iter().find(|n| n.arg(0) == Some(p))
    {
        parent_sym = symbol_of(all, pn, depth + 1);
    }
    let prefix: String = prop(sym, "Reference").chars().take_while(|c| c.is_ascii_alphabetic() || *c == '#').collect();
    if prefix.starts_with('#') {
        return None; // power flags and the like are not parts
    }
    let units = sym.items().iter().skip(1).filter(|n| n.head() == Some("symbol")).filter_map(|n| n.arg(0)).filter_map(|s| s.rsplit('_').nth(1)).filter(|u| *u != "0").collect::<std::collections::HashSet<_>>().len().max(1);
    let pins = if let Some(p) = &parent_sym {
        p.pins.clone()
    } else {
        ordered_pins(raw)
    };
    let nonempty = |s: &str, fallback: &str| if s.is_empty() { fallback.to_string() } else { s.to_string() };
    Some(KicadSymbol {
        value: nonempty(prop(sym, "Value"), &name),
        prefix: nonempty(&prefix, "U"),
        description: nonempty(prop(sym, "Description"), prop(sym, "ki_description")),
        datasheet: prop(sym, "Datasheet").trim_matches('~').to_string(),
        footprint: prop(sym, "Footprint").to_string(),
        name,
        pins,
        drawing: match &parent_sym {
            Some(p) => p.drawing.clone(),
            None => Some(crate::kicad_art::Drawing {
                raw: crate::kicad_art::graphics_sexpr(sym),
                pins: crate::kicad_art::pins_sexpr(sym),
                hide_names: crate::kicad_art::names_hidden(sym),
            }),
        },
        units: parent_sym.as_ref().map_or(units, |p| p.units),
        source: KICAD,
        lcsc: String::new(),
    })
}

/// All parts of a `.kicad_sym` file (power symbols and parts without pins are skipped).
pub fn parse_symbols(text: &str) -> Result<Vec<KicadSymbol>, String> {
    let root = parse_sexpr(text)?;
    if root.head() != Some("kicad_symbol_lib") {
        return Err("KiCad のシンボルライブラリ (.kicad_sym) ではありません".into());
    }
    let all: Vec<&Node> = root.find_all("symbol").collect();
    let v: Vec<KicadSymbol> = all.iter().filter_map(|s| symbol_of(&all, s, 0)).filter(|s| !s.pins.is_empty()).collect();
    if v.is_empty() {
        return Err("取り込める部品 (ピンのあるシンボル) がありません".into());
    }
    Ok(v)
}

// ---------------------------------------------------------------- legacy `.lib` symbols

/// The words of a line of a legacy library; a double-quoted word may hold spaces.
fn words(line: &str) -> Vec<String> {
    let (mut out, mut cur, mut quoted, mut any) = (vec![], String::new(), false, false);
    for c in line.chars() {
        match c {
            '"' => {
                quoted = !quoted;
                any = true;
            }
            c if c.is_whitespace() && !quoted => {
                if any || !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                    any = false;
                }
            }
            c => cur.push(c),
        }
    }
    if any || !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// A legacy (KiCad 4/5, `EESchema-LIBRARY`) `.lib` file, which Ultra Librarian and SnapEDA write for KiCad: the pins (`X` lines) and the
/// fields. The drawing is not taken; the units are merged as for `.kicad_sym`.
pub fn parse_legacy_lib(text: &str) -> Result<Vec<KicadSymbol>, String> {
    if !text.trim_start().starts_with("EESchema-LIBRARY") {
        return Err("KiCad の旧形式のシンボルライブラリ (.lib) ではありません".into());
    }
    let mut out = vec![];
    // the part being read, and its pins
    let mut cur: Option<(KicadSymbol, Vec<RawPin>)> = None;
    let mut in_draw = false;
    // the drawing lines of the part being read
    let mut draw: Vec<Vec<String>> = vec![];
    for line in text.lines() {
        let w = words(line);
        let Some(head) = w.first().map(String::as_str) else { continue };
        match head {
            "DEF" if w.len() >= 8 => {
                let prefix: String = w[2].chars().take_while(|c| c.is_ascii_alphabetic() || *c == '#').collect();
                // power symbols (#PWR ...) are not parts
                cur = (!prefix.starts_with('#')).then(|| {
                    let name = w[1].trim_start_matches('~').to_string();
                    let sym = KicadSymbol {
                        value: name.clone(),
                        name,
                        prefix: if prefix.is_empty() { "U".into() } else { prefix },
                        description: String::new(),
                        datasheet: String::new(),
                        footprint: String::new(),
                        pins: vec![],
                        units: w[7].parse().unwrap_or(1),
                        // DEF name ref unused offset draw_numbers draw_names …
                        drawing: Some(crate::kicad_art::Drawing { hide_names: w[6] == "N", ..Default::default() }),
                        source: KICAD,
                        lcsc: String::new(),
                    };
                    (sym, vec![])
                });
                draw.clear();
                in_draw = false;
            }
            "DRAW" => in_draw = true,
            "ENDDRAW" => in_draw = false,
            "ENDDEF" => {
                if let Some((mut sym, raw)) = cur.take() {
                    if let Some(d) = sym.drawing.as_mut() {
                        d.raw = crate::kicad_art::graphics_legacy(&draw);
                        d.pins = crate::kicad_art::pins_legacy(&draw);
                    }
                    sym.pins = ordered_pins(raw);
                    if !sym.pins.is_empty() {
                        out.push(sym);
                    }
                }
                in_draw = false;
            }
            _ if in_draw && head != "X" => draw.push(w),
            "X" if in_draw && w.len() >= 7 => {
                draw.push(w.clone());
                let Some((_, pins)) = cur.as_mut() else { continue };
                // X name number x y length orientation ...: the orientation is the way the pin points from its connection point
                let (Ok(x), Ok(y)) = (w[3].parse::<f64>(), w[4].parse::<f64>()) else { continue };
                let number = w[2].trim().to_string();
                if number.is_empty() || number == "~" {
                    continue;
                }
                let name = w[1].trim_start_matches('~');
                let name = if name.is_empty() { number.clone() } else { name.to_string() };
                let side = match w[6].as_str() {
                    "R" => PinSide::Left,
                    "L" => PinSide::Right,
                    "U" => PinSide::Bottom,
                    _ => PinSide::Top,
                };
                // the electrical type after the sizes, the unit and the body style: I O B T P U W w C E N
                let kind = w.get(11).and_then(|t| match t.as_str() {
                    "I" => kicad_kind("input"),
                    "O" => kicad_kind("output"),
                    "B" | "T" => kicad_kind("bidirectional"),
                    "P" => kicad_kind("passive"),
                    "W" => kicad_kind("power_in"),
                    "w" => kicad_kind("power_out"),
                    "C" | "E" => kicad_kind("open_collector"),
                    "N" => kicad_kind("no_connect"),
                    _ => None,
                });
                // "X name number x y length orientation sizenum sizename unit convert type"
                let unit = w.get(9).and_then(|u| u.parse().ok()).unwrap_or(0);
                pins.push((side, x, y, number, name, kind, unit));
            }
            h if !in_draw && h.len() == 2 && h.starts_with('F') && w.len() >= 2 => {
                let Some((sym, _)) = cur.as_mut() else { continue };
                let value = w[1].trim_matches('~').to_string();
                match &h[1..] {
                    "1" if !value.is_empty() => sym.value = value,
                    "2" => sym.footprint = value,
                    "3" => sym.datasheet = value,
                    _ => {}
                }
            }
            _ => {}
        }
    }
    if out.is_empty() {
        return Err("取り込める部品 (ピンのあるシンボル) がありません".into());
    }
    Ok(out)
}

/// The symbols of a `.kicad_sym` or a legacy `.lib` file, whichever it is.
pub fn parse_symbol_file(text: &str) -> Result<Vec<KicadSymbol>, String> {
    if text.trim_start().starts_with("EESchema-LIBRARY") { parse_legacy_lib(text) } else { parse_symbols(text) }
}

// ---------------------------------------------------------------- footprints

#[derive(Clone, Debug, PartialEq)]
pub struct KicadFootprint {
    pub name: String,
    pub description: String,
    pub pads: Vec<PadSpec>,
    pub holes: Vec<HoleSpec>,
    /// The body outline the fab layer draws (centre x, centre y, width, height; y up), when it draws one.
    pub body: Option<(f64, f64, f64, f64)>,
    /// Things that could not be carried over faithfully.
    pub warnings: Vec<String>,
}

/// The bounding box of what the front fab layer draws (lines, rectangles, polygons, arcs, circles), y up.
fn fab_box(root: &Node) -> Option<(f64, f64, f64, f64)> {
    let (mut lo, mut hi) = ([f64::MAX; 2], [f64::MIN; 2]);
    let mut add = |x: f64, y: f64| {
        lo = [lo[0].min(x), lo[1].min(-y)];
        hi = [hi[0].max(x), hi[1].max(-y)];
    };
    for g in root.items().iter().skip(1) {
        let Some(head) = g.head() else { continue };
        if !matches!(head, "fp_line" | "fp_rect" | "fp_poly" | "fp_arc" | "fp_circle") || g.find("layer").and_then(|l| l.arg(0)) != Some("F.Fab") {
            continue;
        }
        let pt = |n: &Node| Some((n.num(0)?, n.num(1)?));
        if head == "fp_circle" {
            if let (Some((cx, cy)), Some((ex, ey))) = (g.find("center").and_then(pt), g.find("end").and_then(pt)) {
                let r = ((ex - cx).powi(2) + (ey - cy).powi(2)).sqrt();
                add(cx - r, cy - r);
                add(cx + r, cy + r);
            }
            continue;
        }
        for key in ["start", "mid", "end"] {
            if let Some((x, y)) = g.find(key).and_then(pt) {
                add(x, y);
            }
        }
        if let Some(pts) = g.find("pts") {
            for (x, y) in pts.find_all("xy").filter_map(pt) {
                add(x, y);
            }
        }
    }
    let r = |v: f64| (v * 1000.0).round() / 1000.0;
    (hi[0] > lo[0] && hi[1] > lo[1]).then(|| (r((lo[0] + hi[0]) / 2.0), r((lo[1] + hi[1]) / 2.0), r(hi[0] - lo[0]), r(hi[1] - lo[1])))
}

/// A footprint that comes alone (no `.kicad_sym`) made ready to be a part: a symbol with one pin per pad number, named by its
/// number, and the footprint with its stacked pads made one ([`footprint_alone`]: USB-C's A1 and B12 on one land become pin A1,
/// named "A1/B12"). The pins then want their names, and pins that do the same (four GND) can be made one in the part form.
pub fn symbol_from_footprint(fp: KicadFootprint) -> (KicadSymbol, KicadFootprint) {
    let (mut fp, renamed) = footprint_alone(fp);
    let mut pins: Vec<PinDef> = vec![];
    for p in &fp.pads {
        if !pins.iter().any(|q| q.number == p.pin) {
            let also: Vec<&str> = renamed.iter().filter(|(_, k)| *k == p.pin).map(|(d, _)| d.as_str()).collect();
            let name = std::iter::once(p.pin.as_str()).chain(also).collect::<Vec<_>>().join("/");
            pins.push(PinDef { number: p.pin.clone(), name, side: None, sim_only: false, gap: 0, kind: None, unit: 0 });
        }
    }
    if !renamed.is_empty() {
        fp.warnings.push(format!(
            "同じランドに重なった番号 ({}) は 1 本のピンにしました。",
            renamed.iter().map(|(d, k)| format!("{d}→{k}")).collect::<Vec<_>>().join("、")
        ));
    }
    fp.warnings.push("記号がないので、ピンの名前はパッドの番号のままです。ライブラリ部品の「編集…」でピンに名前を付けてください (同じ名前にしたピンは、ピンの表の「同じ名前をまとめる」で 1 本にできます)。".into());
    pins.sort_by_key(|p| natural(&p.number));
    let n = fp.name.to_ascii_uppercase();
    let prefix = if ["USB", "CONN", "HEADER", "JACK", "RECEPTACLE", "SOCKET", "PINHEADER"].iter().any(|k| n.contains(k)) {
        "J"
    } else if n.starts_with("SW") || n.contains("SWITCH") || n.contains("BUTTON") {
        "SW"
    } else {
        "U"
    };
    let sym = KicadSymbol {
        name: fp.name.clone(),
        prefix: prefix.into(),
        value: fp.name.clone(),
        description: fp.description.clone(),
        datasheet: String::new(),
        footprint: fp.name.clone(),
        pins,
        units: 1,
        drawing: None,
        source: KICAD,
        lcsc: String::new(),
    };
    (sym, fp)
}

/// A footprint read alone, made ready to be a part with [`symbol_from_footprint`]: the same pad twice (the same number on the same
/// land, as KiCad stacks them) becomes one, and lands that carry two numbers (A1 and B12 of a USB-C receptacle) keep the first.
/// The pin names then say both numbers ("A1/B12").
pub fn footprint_alone(mut fp: KicadFootprint) -> (KicadFootprint, Vec<(String, String)>) {
    let same = |a: &PadSpec, b: &PadSpec| (a.x - b.x).abs() < 1e-4 && (a.y - b.y).abs() < 1e-4;
    // the numbers in the order they first come; numbers stacked on one land join, the earliest one leading
    let mut order: Vec<String> = vec![];
    for p in &fp.pads {
        if !order.contains(&p.pin) {
            order.push(p.pin.clone());
        }
    }
    let rank = |s: &str| order.iter().position(|o| o == s).unwrap_or(usize::MAX);
    let mut lead: std::collections::HashMap<String, String> = std::collections::HashMap::new();
    let root = |lead: &std::collections::HashMap<String, String>, s: &str| {
        let mut s = s.to_string();
        while let Some(n) = lead.get(&s) {
            s = n.clone();
        }
        s
    };
    for (i, a) in fp.pads.iter().enumerate() {
        for b in &fp.pads[i + 1..] {
            if same(a, b) && a.pin != b.pin {
                let (ra, rb) = (root(&lead, &a.pin), root(&lead, &b.pin));
                if ra != rb {
                    let (keep, drop) = if rank(&ra) < rank(&rb) { (ra, rb) } else { (rb, ra) };
                    lead.insert(drop, keep);
                }
            }
        }
    }
    let mut renamed: Vec<(String, String)> = order.iter().filter(|o| lead.contains_key(*o)).map(|o| (o.clone(), root(&lead, o))).collect();
    renamed.sort_by_key(|(d, _)| rank(d));
    let mut kept = fp.pads;
    for p in &mut kept {
        if let Some((_, k)) = renamed.iter().find(|(d, _)| *d == p.pin) {
            p.pin = k.clone();
        }
    }
    let mut seen: Vec<PadSpec> = vec![];
    for p in kept {
        if !seen.iter().any(|k| same(k, &p) && k.pin == p.pin) {
            seen.push(p);
        }
    }
    fp.pads = seen;
    (fp, renamed)
}

/// "A10" after "A9", "12" after "2".
fn natural(s: &str) -> (String, u64, String) {
    let i = s.find(|c: char| c.is_ascii_digit()).unwrap_or(s.len());
    let j = s[i..].find(|c: char| !c.is_ascii_digit()).map_or(s.len(), |j| i + j);
    (s[..i].to_string(), s[i..j].parse().unwrap_or(0), s[j..].to_string())
}

/// Does the pad have copper on the front, and on the back? (Without a list of layers: on the front.)
fn copper_sides(pad: &Node) -> (bool, bool) {
    let Some(l) = pad.find("layers") else { return (true, false) };
    let on = |side: &str| l.items().iter().skip(1).filter_map(|n| n.text()).any(|t| t == side || matches!(t, "*.Cu" | "F&B.Cu"));
    (on("F.Cu"), on("B.Cu"))
}

/// What a footprint file has in copper that a part of ours cannot hold, in words: pieces without a number, lines drawn in copper (an
/// antenna, the bridge of a solder jumper), and the pads on the back (`back`: their pins).
fn lost_copper(root: &Node, back: &[String]) -> Vec<String> {
    let mut out = vec![];
    let bare = root.find_all("pad").filter(|p| p.arg(0).unwrap_or("").is_empty() && p.arg(1) != Some("np_thru_hole") && copper_sides(p) != (false, false) && p.find("layers").is_some()).count();
    let drawn = ["fp_line", "fp_arc", "fp_circle", "fp_rect", "fp_poly", "fp_curve"]
        .iter()
        .flat_map(|k| root.find_all(k))
        .filter(|g| g.find("layer").and_then(|l| l.arg(0)).is_some_and(|l| l.ends_with(".Cu")))
        .count();
    if bare + drawn > 0 {
        out.push(format!(
            "番号のない銅のパッド {bare} 個と、銅の層に描かれた線や図形 {drawn} 個は読み込んでいません。アンテナや、パッドどうしが銅でつながったはんだジャンパーでは、その銅を基板の上で配線やベタとして描き足してください"
        ));
    }
    if !back.is_empty() {
        out.push(format!("裏の面だけにある銅のパッド (ピン {}) は読み込んでいません。放熱用なら、基板の裏に GND などのベタを敷いてビアでつないでください", back.join("、")));
    }
    out
}

/// A `.kicad_mod` file (KiCad 6 and later `footprint`, older `module`).
pub fn parse_footprint(text: &str) -> Result<KicadFootprint, String> {
    let root = parse_sexpr(text)?;
    if !matches!(root.head(), Some("footprint") | Some("module")) {
        return Err("KiCad のフットプリント (.kicad_mod) ではありません".into());
    }
    let mut fp = KicadFootprint {
        name: root.arg(0).unwrap_or("footprint").to_string(),
        description: root.find("descr").and_then(|d| d.arg(0)).unwrap_or("").to_string(),
        pads: vec![],
        holes: vec![],
        body: fab_box(&root),
        warnings: vec![],
    };
    let mut odd_shape = false;
    let mut odd_angle = false;
    let mut filled_hole = false;
    // (a footprint saved from the back of a board has all its pads there: it is read as it is)
    let any_front = root.find_all("pad").any(|p| !p.arg(0).unwrap_or("").is_empty() && copper_sides(p).0);
    let mut back: Vec<String> = vec![];
    for pad in root.find_all("pad") {
        let number = pad.arg(0).unwrap_or("").to_string();
        let kind = pad.arg(1).unwrap_or("smd");
        let shape = pad.arg(2).unwrap_or("rect");
        let (Some(at), Some(size)) = (pad.find("at"), pad.find("size")) else { continue };
        let (x, y) = (at.num(0).unwrap_or(0.0), -at.num(1).unwrap_or(0.0));
        let angle = at.num(2).unwrap_or(0.0).rem_euclid(360.0);
        let quarter = (angle - 90.0).abs() < 1e-6 || (angle - 270.0).abs() < 1e-6;
        let (mut w, mut h) = (size.num(0).unwrap_or(0.0), size.num(1).unwrap_or(0.0));
        if quarter {
            std::mem::swap(&mut w, &mut h);
        }
        // `(drill D)`, `(drill oval W H)`, optionally followed by `(offset ..)`.
        let (mut drill, mut slot, mut slot_v) = (None, 0.0, false);
        if let Some(d) = pad.find("drill") {
            let (a, b) = if d.arg(0) == Some("oval") { (d.num(1), d.num(2)) } else { (d.num(0), None) };
            if let Some(a) = a.filter(|a| *a > 0.0) {
                match b.filter(|b| *b > 0.0 && (*b - a).abs() > 1e-6) {
                    Some(b) if b > a => (drill, slot, slot_v) = (Some(a), b, true),
                    Some(b) => (drill, slot) = (Some(b), a),
                    None => drill = Some(a),
                }
                if quarter && slot > 0.0 {
                    slot_v = !slot_v;
                }
            }
        }
        if kind == "np_thru_hole" {
            if let Some(d) = drill {
                fp.holes.push(HoleSpec { x, y, drill: d, slot, slot_v });
            }
            continue;
        }
        if number.is_empty() || w <= 0.0 {
            continue; // paste / mask apertures and the like
        }
        match copper_sides(pad) {
            (false, false) => continue, // an opening of the mask or the paste with the pad's number
            (false, true) if any_front => {
                if !back.contains(&number) {
                    back.push(number);
                }
                continue;
            }
            _ => {}
        }
        // a shape of its own: a polygon pad (one without a hole; the others get the nearest plain shape below)
        if drill.is_none() && kicad_pad::needs_outline(pad, shape, angle) {
            let (w, h) = if quarter { (h, w) } else { (w, h) };
            if let Some(o) = kicad_pad::outlines(pad, shape, w, h, angle)
                && let Some(all) = o.shapes.iter().map(kicad_pad::placed).collect::<Option<Vec<_>>>()
            {
                filled_hole |= o.filled_hole;
                for (at, poly) in all {
                    let (lo, hi) = Shape { verts: poly.clone() }.bounds().unwrap_or_default();
                    fp.pads.push(PadSpec { pin: number.clone(), x: x + at.x, y: y + at.y, shape: "poly".into(), w: hi.x - lo.x, h: hi.y - lo.y, r: 0.0, drill: None, slot: 0.0, slot_v: false, poly });
                }
                continue;
            }
        }
        odd_angle |= !quarter && shape != "circle" && angle.abs() > 1e-6 && (angle - 180.0).abs() > 1e-6;
        let (shape_name, ww, hh) = match shape {
            "rect" | "trapezoid" => ("rect", w, h),
            "roundrect" => ("roundrect", w, h),
            "oval" => ("oval", w, h),
            "circle" => ("circle", w, w),
            _ => {
                odd_shape = true;
                ("rect", w, h)
            }
        };
        // KiCad's `(roundrect_rratio 0.25)`; absent means its default
        let r = if shape == "roundrect" { pad.find("roundrect_rratio").and_then(|n| n.num(0)).unwrap_or(pcb_core::model::ROUNDRECT_DEFAULT) } else { 0.0 };
        if matches!(shape, "trapezoid" | "custom") {
            odd_shape = true;
        }
        fp.pads.push(PadSpec { pin: number, x, y, shape: shape_name.into(), w: ww, h: hh, r, drill, slot, slot_v, poly: vec![] });
    }
    fp.warnings.extend(lost_copper(&root, &back));
    if fp.pads.is_empty() {
        return Err("パッドが 1 つもありません。ファイルを確かめてください".into());
    }
    if odd_shape {
        fp.warnings.push("穴のある台形・自由形状のパッドは四角に置き換えました。ランドの形をデータシートで確かめてください".into());
    }
    if filled_hole {
        fp.warnings.push("自由形状のパッドの中の抜き (穴) は埋めました。ランドの形をデータシートで確かめてください".into());
    }
    if odd_angle {
        fp.warnings.push("穴のあるパッドの斜めの角度は無視しました".into());
    }
    Ok(fp)
}

// ---------------------------------------------------------------- to a part

/// Make a part from a KiCad symbol and (optionally) footprint.
/// Without a footprint, a single row of through-hole pads (2.54mm) stands in; replace it before ordering.
pub fn to_part(sym: &KicadSymbol, fp: Option<&KicadFootprint>) -> Result<PartDef, String> {
    let mut pins = sym.pins.clone();
    let mut notes = vec![];
    let drawn = pins.iter().map(|p| p.unit).max().unwrap_or(0);
    if drawn > 0 {
        notes.push(format!("{} ユニットの部品を、ユニット A〜{} として取り込みました (電源のピンはユニット A)。回路図で「次のユニットを置く」で置けます。", drawn + 1, (b'A' + drawn) as char));
    } else if sym.units > 1 {
        notes.push(format!("{} ユニットの部品を 1 つの記号にまとめています。", sym.units));
    }
    // A two-pin R / C / L is drawn with the usual symbol.
    let glyph = if pins.len() == 2 {
        match sym.prefix.as_str() {
            "R" => "resistor",
            "L" => "inductor",
            "C" if sym.name.starts_with("CP") => "electrolytic",
            "C" => "capacitor",
            _ => "",
        }
    } else {
        ""
    };
    if !glyph.is_empty() {
        pins[0].side = Some(PinSide::Left);
        pins[1].side = Some(PinSide::Right);
    }
    // KiCad's drawing, when our layout can put every pin where KiCad has it (a part of one unit, not drawn as R / C / L)
    let mut symbol_art = None;
    if let Some(d) = sym.drawing.as_ref().filter(|d| glyph.is_empty() && drawn == 0 && sym.units <= 1 && !d.raw.is_empty()) {
        match crate::kicad_art::fit(&d.raw, &d.pins, d.hide_names) {
            Some((art, gaps)) if d.pins.len() == pins.len() => {
                for p in &mut pins {
                    if let Some(k) = d.pins.iter().find(|q| q.number == p.number) {
                        p.side = Some(k.side);
                    }
                    p.gap = gaps.iter().find(|g| g.0 == p.number).map_or(0, |g| g.1);
                }
                symbol_art = Some(art);
            }
            _ => notes.push("記号の絵は、ピンの並びを合わせられなかったので取り込まず、箱の形にしました。".into()),
        }
    }
    let (package, footprint_name) = match fp {
        Some(f) => {
            for p in &pins {
                if !f.pads.iter().any(|pad| pad.pin == p.number) {
                    return Err(format!(
                        "シンボルのピン {} ({}) に対応するパッドが、フットプリント {} にありません。組み合わせが違う可能性があります",
                        p.number, p.name, f.name
                    ));
                }
            }
            notes.extend(f.warnings.iter().cloned());
            (PackageSpec::Explicit { pads: f.pads.clone(), holes: f.holes.clone() }, Some(f.name.clone()))
        }
        None => {
            notes.push("フットプリントは仮のもの (2.54mm の 1 列) です。基板に使う前に、本物のフットプリントに替えてください。".into());
            let n = pins.len() as f64;
            let pads = pins
                .iter()
                .enumerate()
                .map(|(i, p)| PadSpec {
                    pin: p.number.clone(),
                    x: (i as f64 - (n - 1.0) / 2.0) * 2.54,
                    y: 0.0,
                    shape: if i == 0 { "rect" } else { "circle" }.into(),
                    w: 1.7,
                    h: 1.7,
                    r: 0.0,
                    drill: Some(1.0),
                    slot: 0.0,
                    slot_v: false,
                    poly: vec![],
                })
                .collect();
            (PackageSpec::Explicit { pads, holes: vec![] }, None)
        }
    };
    let mut description = sym.description.clone();
    if !notes.is_empty() {
        if !description.is_empty() {
            description.push(' ');
        }
        description.push_str(&format!("({} から取り込み。{} シミュレーションモデルはありません。)", sym.source, notes.join(" ")));
    } else {
        description.push_str(&format!(" ({} から取り込み。シミュレーションモデルはありません。)", sym.source));
    }
    Ok(PartDef {
        model_sheet: None,
        silk: vec![],
        symbol_art,
        height: None,
        name: sym.name.clone(),
        category: sym.source.into(),
        description,
        datasheet: sym.datasheet.clone(),
        prefix: sym.prefix.clone(),
        value: Some(sym.value.clone()),
        pins,
        package,
        footprint_name,
        sim: None,
        ratings: None,
        glyph: glyph.into(),
        body: fp.and_then(|f| f.body).map(|(x, y, w, h)| pcb_core::body::BodySpec {
            shape: "rect".into(),
            w,
            h,
            x,
            y,
            mark: Default::default(),
            mark_pin: String::new(),
            color_code: None,
        }),
        shops: if sym.lcsc.is_empty() { Default::default() } else { std::collections::BTreeMap::from([("lcsc".to_string(), sym.lcsc.clone())]) },
        land_unverified: false,
        model3d: None,
        model3d_src: None,
        swap: None,
        programming: vec![],
        companions: vec![],
            sheet: None,
    })
}

// ---------------------------------------------------------------- a maker's zip

/// What a library-maker's zip (Ultra Librarian, SnapEDA ... with "KiCad" chosen) holds.
#[derive(Clone, Debug, Default)]
pub struct KicadPackage {
    pub symbols: Vec<KicadSymbol>,
    pub footprints: Vec<KicadFootprint>,
    /// The 3D model (file name, bytes), when the zip has one (the makers add it only when it was asked for at the download).
    pub step: Option<(String, Vec<u8>)>,
    /// Files of the zip that could not be read.
    pub warnings: Vec<String>,
}

/// The largest file read from a zip (a STEP file is the big one).
const MAX_ENTRY: u64 = 64 << 20;

/// Reads the symbols (`.kicad_sym` or legacy `.lib`), footprints (`.kicad_mod`) and the STEP model of a zip.
pub fn read_package(path: &std::path::Path) -> Result<KicadPackage, String> {
    use std::io::Read;
    let file = std::fs::File::open(path).map_err(|e| format!("zip を開けませんでした: {e}"))?;
    let mut zip = zip::ZipArchive::new(file).map_err(|e| format!("zip として読めませんでした: {e}。ダウンロードした zip をそのまま選んでください"))?;
    let mut pkg = KicadPackage::default();
    for i in 0..zip.len() {
        let Ok(f) = zip.by_index(i) else { continue };
        let name = f.name().to_string();
        let base = name.rsplit('/').next().unwrap_or(&name).to_string();
        if f.is_dir() || name.starts_with("__MACOSX") || base.starts_with("._") {
            continue;
        }
        let ext = base.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default();
        if !matches!(ext.as_str(), "kicad_sym" | "lib" | "kicad_mod" | "step" | "stp") {
            continue;
        }
        if f.size() > MAX_ENTRY {
            pkg.warnings.push(format!("{base} は大きすぎるので読みませんでした"));
            continue;
        }
        let mut bytes = vec![];
        if f.take(MAX_ENTRY).read_to_end(&mut bytes).is_err() {
            pkg.warnings.push(format!("{base} を読めませんでした"));
            continue;
        }
        match ext.as_str() {
            "step" | "stp" => {
                if pkg.step.is_none() {
                    pkg.step = Some((base, bytes));
                }
            }
            "kicad_mod" => match parse_footprint(&String::from_utf8_lossy(&bytes)) {
                Ok(fp) => pkg.footprints.push(fp),
                Err(e) => pkg.warnings.push(format!("{base}: {e}")),
            },
            // a `.lib` that is not a symbol library (a SPICE library, say) is passed over
            _ => match parse_symbol_file(&String::from_utf8_lossy(&bytes)) {
                Ok(s) => pkg.symbols.extend(s),
                Err(e) if ext == "kicad_sym" => pkg.warnings.push(format!("{base}: {e}")),
                Err(_) => {}
            },
        }
    }
    if pkg.symbols.is_empty() {
        return Err("この zip には KiCad のシンボル (.kicad_sym か、旧形式の .lib) が見つかりませんでした。ダウンロードのとき、形式に「KiCad」を選んだ zip を選んでください".into());
    }
    Ok(pkg)
}

/// The footprint of the package that goes with a symbol: the only one there is, or the one named as the symbol asks for it (or as the
/// symbol is called).
pub fn pick_footprint(sym: &KicadSymbol, fps: &[KicadFootprint]) -> Option<usize> {
    if fps.len() == 1 {
        return Some(0);
    }
    let asked = sym.footprint.rsplit(':').next().unwrap_or("");
    fps.iter().position(|f| !asked.is_empty() && f.name.eq_ignore_ascii_case(asked)).or_else(|| fps.iter().position(|f| f.name.eq_ignore_ascii_case(&sym.name)))
}
