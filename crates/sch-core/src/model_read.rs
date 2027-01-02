//! A `.subckt` drawn (候補 Q32): the text of a model, as the templates of the part form and the bundled parts have it, back to a drawing of
//! [`crate::model_sheet`]. The elements are joined by labels and laid out by `tidy`. What the drawing has no element for (a model
//! that calls another, coupled coils) is refused with the line that says so, never left out.

use crate::model_sheet::{element, with_nodes, Terminal, CELL};
use crate::{CustomSymbol, Kind, Label, PinSide, Pt, Schematic, SymPin, Wire};
use std::collections::HashMap;

/// The drawing read from a text.
#[derive(Clone, Debug, PartialEq)]
pub struct Drawn {
    /// The sheet, without the ports of the pins: the nets of the pins are labelled with the pins' names.
    pub sch: Schematic,
    /// The parameters of the header, as `ModelSheet::values` has them.
    pub values: String,
}

/// The lines of a SPICE text with the `+` lines joined, the comments and the empty lines left out.
fn logical(text: &str) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for l in text.lines() {
        let l = l.split(';').next().unwrap_or("").trim();
        if l.is_empty() || l.starts_with('*') {
            continue;
        }
        match (l.strip_prefix('+'), out.last_mut()) {
            (Some(more), Some(last)) => *last = format!("{last} {}", more.trim()),
            _ => out.push(l.to_string()),
        }
    }
    out
}

/// `.model NAME TYPE(…)` as (type, what is in the brackets).
fn model_line(l: &str) -> Option<(String, String, String)> {
    let rest = l.get(..6).filter(|h| h.eq_ignore_ascii_case(".model")).map(|_| l[6..].trim())?;
    let (name, rest) = rest.split_once(char::is_whitespace)?;
    let rest = rest.trim();
    let end = rest.find(|c: char| c == '(' || c.is_whitespace()).unwrap_or(rest.len());
    let inside = rest[end..].trim();
    let inside = inside.strip_prefix('(').map_or(inside, |i| i.strip_suffix(')').unwrap_or(i));
    Some((name.to_ascii_lowercase(), rest[..end].to_ascii_uppercase(), inside.split_whitespace().collect::<Vec<_>>().join(" ")))
}

/// The first `n` words of a line and what follows them.
fn words(l: &str, n: usize) -> Option<(Vec<&str>, &str)> {
    let mut rest = l.trim();
    let mut out = vec![];
    for _ in 0..n {
        let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
        if end == 0 {
            return None;
        }
        out.push(&rest[..end]);
        rest = rest[end..].trim_start();
    }
    Some((out, rest))
}

/// The nets of the drawing by the nodes of the text.
struct Nets {
    of: HashMap<String, String>,
    taken: Vec<String>,
    /// The name of node 0 where a pin is joined to it.
    zero: &'static str,
}

impl Nets {
    fn name(&mut self, node: &str) -> String {
        let key = node.to_ascii_lowercase();
        if key == "0" {
            return self.zero.into();
        }
        if let Some(n) = self.of.get(&key) {
            return n.clone();
        }
        // an inner node that is called as a pin is (or as the ground is) gets a name of its own
        let mut n = node.to_string();
        while self.taken.iter().any(|t| t.eq_ignore_ascii_case(&n)) {
            n.push_str("_i");
        }
        self.taken.push(n.clone());
        self.of.insert(key, n.clone());
        n
    }
}

/// A part of the drawing: what it is, its name, its value and the nets of its pins in order.
struct Piece {
    what: Result<Kind, CustomSymbol>,
    refdes: String,
    value: String,
    nets: Vec<String>,
}

/// The digital cell of a line (`Yname kind out outb vss vcc …`): its value with `#n` in place of its nodes, and its pins.
fn cell(rest: &str, nets: &mut Nets) -> (String, CustomSymbol, Vec<String>) {
    let mut pins: Vec<SymPin> = vec![];
    let mut on: Vec<String> = vec![];
    let mut put = |node: &str, name: String, side: PinSide| -> String {
        if node == "0" {
            return "0".into();
        }
        pins.push(SymPin { number: (pins.len() + 1).to_string(), name, side, sim_only: false, gap: 0, kind: None, unit: 0 });
        on.push(nets.name(node));
        format!("#{}", pins.len())
    };
    let mut inputs = 0;
    let out: Vec<String> = rest
        .split_whitespace()
        .enumerate()
        .map(|(i, w)| match (i, w.split_once('=')) {
            (1, _) => put(w, "OUT".into(), PinSide::Right),
            (2, _) => put(w, "/OUT".into(), PinSide::Right),
            (3, _) => put(w, "-".into(), PinSide::Bottom),
            (4, _) => put(w, "+".into(), PinSide::Top),
            (0..=9, _) => w.to_string(),
            (_, Some((k, v))) if matches!(k.to_ascii_lowercase().as_str(), "oe" | "we") => format!("{k}={}", put(v, k.to_ascii_uppercase(), PinSide::Left)),
            (_, Some((k, v))) if matches!(k.to_ascii_lowercase().as_str(), "outs" | "dins") => {
                let (name, side) = if k.eq_ignore_ascii_case("outs") { ("Q", PinSide::Right) } else { ("D", PinSide::Left) };
                format!("{k}={}", v.split(',').enumerate().map(|(b, n)| put(n, format!("{name}{b}"), side)).collect::<Vec<_>>().join(","))
            }
            (_, Some(_)) => w.to_string(),
            _ => {
                inputs += 1;
                put(w, format!("IN{inputs}"), PinSide::Left)
            }
        })
        .collect();
    (out.join(" "), CustomSymbol { pins, ..CELL.symbol() }, on)
}

/// The model `name` of `text` as a drawing; `terminals` are the part's pins in the order of the model's nodes. Err: why it cannot be
/// drawn, in words for the person.
pub fn from_subckt(text: &str, name: &str, terminals: &[Terminal]) -> Result<Drawn, Vec<String>> {
    let lines = logical(text);
    let is = |l: &str, head: &str| l.split_whitespace().next().is_some_and(|w| w.eq_ignore_ascii_case(head));
    let heads: Vec<usize> = (0..lines.len()).filter(|i| is(&lines[*i], ".subckt")).collect();
    let at = heads
        .iter()
        .copied()
        .find(|i| lines[*i].split_whitespace().nth(1).is_some_and(|n| n.eq_ignore_ascii_case(name)))
        .or(heads.first().copied())
        .ok_or_else(|| vec!["モデルの文に .subckt がありません".to_string()])?;
    let end = (at..lines.len()).find(|i| is(&lines[*i], ".ends")).unwrap_or(lines.len());
    let models: HashMap<String, (String, String)> = lines.iter().filter_map(|l| model_line(l)).map(|(n, t, v)| (n, (t, v))).collect();
    let head: Vec<&str> = lines[at].split_whitespace().skip(2).collect();
    let cut = head.iter().position(|w| w.contains('=') || w.eq_ignore_ascii_case("params:")).unwrap_or(head.len());
    let values = head[cut..].iter().filter_map(|w| w.split_once('=')).map(|(k, v)| format!("{k} = {v}")).collect::<Vec<_>>().join("\n");
    let nodes = &head[..cut];
    if nodes.len() != terminals.len() {
        return Err(vec![format!("モデルの端子は {} 本、「ノード順のピン番号」は {} 本で、数が合いません", nodes.len(), terminals.len())]);
    }
    if let Some(t) = terminals.iter().find(|t| t.name == "0") {
        return Err(vec![format!("ピン {} の名前「0」は、SPICE の基準 (0 番) と区別できないので図にできません。ピンの名前を D0 のように変えてください", t.number)]);
    }
    let body: Vec<&String> = lines[at + 1..end].iter().collect();
    let mut errors: Vec<String> = vec![];
    let mut nets = Nets { of: HashMap::new(), taken: vec!["GND".into(), "0".into()], zero: if terminals.iter().any(|t| t.name.eq_ignore_ascii_case("GND")) { "0" } else { "GND" } };
    // the pins of one name share one net: the text must have them joined by next to nothing, or the other unused
    let mut tied: Vec<usize> = vec![];
    for (i, (node, t)) in nodes.iter().zip(terminals).enumerate() {
        let same = |k: usize, a: &str, b: &str| {
            words(body[k], 4).is_some_and(|(w, _)| {
                w[0].starts_with(['R', 'r']) && ((w[1].eq_ignore_ascii_case(a) && w[2].eq_ignore_ascii_case(b)) || (w[1].eq_ignore_ascii_case(b) && w[2].eq_ignore_ascii_case(a))) && matches!(w[3], "0" | "1u" | "1m" | "10m" | "0.001" | "0.01")
            })
        };
        if let Some(first) = terminals[..i].iter().position(|x| x.name == t.name) {
            let used = body.iter().any(|l| l.split(|c: char| c.is_whitespace() || matches!(c, '(' | ')' | ',' | '=')).skip(1).any(|w| w.eq_ignore_ascii_case(node)));
            let tie: Vec<usize> = (0..body.len()).filter(|k| same(*k, node, nodes[first])).collect();
            if used && tie.is_empty() {
                errors.push(format!("ピン {} と {} は同じ名前「{}」ですが、モデルでは別の端子です。図では同じ名前が 1 本につながるので、ピンの名前を分けてください", terminals[first].number, t.number, t.name));
            }
            tied.extend(tie);
        }
        nets.of.entry(node.to_ascii_lowercase()).or_insert_with(|| t.name.clone());
        nets.taken.push(t.name.clone());
    }
    let mut pieces: Vec<Piece> = vec![];
    for (_, l) in body.iter().enumerate().filter(|(k, _)| !tied.contains(k)) {
        let first = l.chars().next().unwrap_or(' ').to_ascii_uppercase();
        if first == '.' {
            if !is(l, ".model") {
                errors.push(format!("「{l}」は図にできません"));
            }
            continue;
        }
        let refdes: String = l.split_whitespace().next().unwrap_or("").chars().enumerate().map(|(i, c)| if i == 0 { first } else { c }).collect();
        // an expression with the nets in place of the nodes ("0" is known there as it is)
        let expr = |nets: &mut Nets, text: &str| {
            let cellref = std::cell::RefCell::new(nets);
            with_nodes(text, &|n| {
                if n == "0" {
                    return Some("0".into());
                }
                let net = cellref.borrow_mut().name(n);
                (!net.contains(|c: char| "(),{}".contains(c) || c.is_whitespace())).then_some(net)
            })
            .map_err(|n| format!("{refdes}: 式の V({n}) のピンの名前に、かっこや区切りの文字があるので、図の式に書けません。ピンの名前を短くしてください"))
        };
        let part = |id: &str| element(id).map(|e| e.symbol()).unwrap_or_default();
        // the parameters of the `.model` a line names
        let model = |name: &str| models.get(&name.to_ascii_lowercase()).cloned().ok_or_else(|| format!("{refdes}: .model {name} が文にありません"));
        let piece = || format!("{refdes}: 「{}」は読めません", l.chars().take(60).collect::<String>());
        let mut read = || -> Result<Piece, String> {
            let (what, value, on, refdes) = match first {
                'R' | 'C' | 'L' | 'V' | 'I' => {
                    let (w, rest) = words(l, 3).filter(|w| !w.1.is_empty()).ok_or_else(piece)?;
                    let (a, b) = (nets.name(w[1]), nets.name(w[2]));
                    let kind = match first {
                        'R' => Kind::Resistor,
                        'C' => Kind::Capacitor,
                        'L' => Kind::Inductor,
                        'V' => Kind::VSource,
                        _ => Kind::ISource,
                    };
                    // SPICE's current goes in at the first node; ours comes out of +
                    (Ok(kind), expr(&mut nets, rest)?, if first == 'I' { vec![b, a] } else { vec![a, b] }, refdes.clone())
                }
                'B' => {
                    let (w, rest) = words(l, 3).ok_or_else(piece)?;
                    let (kind, formula) = rest.split_once('=').ok_or_else(piece)?;
                    let (a, b) = (nets.name(w[1]), nets.name(w[2]));
                    let formula = expr(&mut nets, formula.trim())?;
                    match kind.trim().to_ascii_uppercase().as_str() {
                        "V" => (Err(part("MODEL_V")), formula, vec![a, b], refdes.clone()),
                        "I" => (Err(part("MODEL_I")), formula, vec![b, a], refdes.clone()),
                        _ => return Err(piece()),
                    }
                }
                'E' | 'G' => {
                    let (w, rest) = words(l, 6).filter(|w| w.1.is_empty()).ok_or_else(piece)?;
                    let (a, b) = (nets.name(w[1]), nets.name(w[2]));
                    let read = if w[4] == "0" { format!("V({})", w[3]) } else { format!("V({},{})", w[3], w[4]) };
                    let formula = expr(&mut nets, &format!("{}*{read}{rest}", w[5]))?;
                    let (id, on) = if first == 'E' { ("MODEL_V", vec![a, b]) } else { ("MODEL_I", vec![b, a]) };
                    (Err(part(id)), formula, on, format!("B{refdes}"))
                }
                'D' | 'Q' | 'J' | 'M' | 'S' => {
                    let n = match first {
                        'D' => 2,
                        'Q' | 'J' => 3,
                        _ => 4,
                    };
                    let (w, rest) = words(l, n + 2).ok_or_else(piece)?;
                    let (kind, params) = model(w[n + 1])?;
                    if !rest.is_empty() || (first == 'M' && !w[3].eq_ignore_ascii_case(w[4])) {
                        return Err(format!("{refdes}: 面積の倍率やソースと別の基板の端子は、図の素子では表せません"));
                    }
                    let id = match (first, kind.as_str()) {
                        ('D', "D") => "MODEL_D",
                        ('Q', "NPN") => "MODEL_NPN",
                        ('Q', "PNP") => "MODEL_PNP",
                        ('M', "NMOS") => "MODEL_NMOS",
                        ('M', "PMOS") => "MODEL_PMOS",
                        ('J', "NJF") => "MODEL_NJF",
                        ('J', "PJF") => "MODEL_PJF",
                        ('S', "SW") => "MODEL_SW",
                        _ => return Err(format!("{refdes}: 種類 {kind} の素子は図にありません")),
                    };
                    (Err(part(id)), params, w[1..=n.min(if first == 'M' { 3 } else { n })].iter().map(|x| nets.name(x)).collect(), refdes.clone())
                }
                'Y' => {
                    let (_, rest) = words(l, 1).ok_or_else(piece)?;
                    if rest.split_whitespace().count() < 11 {
                        return Err(piece());
                    }
                    let (value, sym, on) = cell(rest, &mut nets);
                    (Err(sym), value, on, refdes.clone())
                }
                'X' => return Err(format!("{refdes}: 中で別のモデル (.subckt) を呼んでいるので、図にできません")),
                'K' => return Err(format!("{refdes}: 結合したコイルは図に直せません。図では「トランス」を使って描いてください")),
                _ => return Err(format!("{refdes}: この素子 ({first}) は図にありません")),
            };
            Ok(Piece { what, refdes, value, nets: on })
        };
        match read() {
            Ok(mut p) => {
                while pieces.iter().any(|q| q.refdes.eq_ignore_ascii_case(&p.refdes)) {
                    p.refdes.push_str("_2");
                }
                pieces.push(p);
            }
            Err(e) => errors.push(e),
        }
    }
    if pieces.is_empty() && errors.is_empty() {
        errors.push("モデルの文に素子がありません".into());
    }
    if !errors.is_empty() {
        return Err(errors);
    }
    Ok(Drawn { sch: laid_out(pieces), values })
}

/// A part's own `.model` (no `.subckt`: a diode or a transistor by its parameters) as a drawing; `element` is the letter SPICE has for it.
pub fn from_model(text: &str, element: &str, terminals: &[Terminal]) -> Result<Drawn, Vec<String>> {
    let name = logical(text).iter().find_map(|l| model_line(l)).map(|m| m.0).ok_or_else(|| vec!["モデルの文に .model がありません".to_string()])?;
    let on: Vec<String> = (0..terminals.len()).map(|i| format!("t{i}")).collect();
    let bulk = if element.eq_ignore_ascii_case("M") && on.len() == 3 { " t2" } else { "" };
    let nodes = on.join(" ");
    from_subckt(&format!(".subckt X {nodes}\n{element}1 {nodes}{bulk} {name}\n.ends\n{text}"), "X", terminals)
}

/// The pieces on a sheet, joined by labels and tidied.
fn laid_out(pieces: Vec<Piece>) -> Schematic {
    let mut s = Schematic::default();
    let mut x = 0;
    for p in pieces {
        let i = match p.what {
            Ok(kind) => s.add(kind, (x, 0), 0),
            Err(sym) => s.add_custom(sym, &p.value, "", (x, 0), 0),
        };
        (s.components[i].refdes, s.components[i].value) = (p.refdes, p.value);
        let c = s.components[i].pos;
        let ends: Vec<Pt> = s.components[i].pins().into_iter().map(|q| q.1).collect();
        for (q, net) in ends.iter().zip(p.nets) {
            let end = (q.0 + 2 * (q.0 - c.0).signum(), if q.0 == c.0 { q.1 + 2 * (q.1 - c.1).signum() } else { q.1 });
            s.wires.push(Wire { a: *q, b: end });
            s.labels.push(Label { pos: end, text: net });
        }
        x = ends.iter().map(|q| q.0).max().unwrap_or(x) + 20;
    }
    let mut s = crate::tidy::tidy(&s, None).map(|t| t.0).unwrap_or(s);
    in_columns(&mut s);
    s
}

/// The room between two columns (the values stand beside the parts) and between two groups of one column, in grid steps.
const COLUMN_GAP: i32 = 26;
const ROW_GAP: i32 = 6;

/// The groups of the sheet (what wires join) put in columns, so that a model of many small groups, which `tidy` sets one under another,
/// has the shape of a screen. Groups whose boxes overlap stay together as they are.
fn in_columns(s: &mut Schematic) {
    struct Group {
        lo: Pt,
        hi: Pt,
        parts: Vec<usize>,
        wires: Vec<usize>,
        labels: Vec<usize>,
    }
    let mut groups: Vec<Group> = vec![];
    let boxed = |pts: &[Pt], pad: i32| ((pts.iter().map(|p| p.0).min().unwrap_or(0) - pad, pts.iter().map(|p| p.1).min().unwrap_or(0) - pad), (pts.iter().map(|p| p.0).max().unwrap_or(0) + pad, pts.iter().map(|p| p.1).max().unwrap_or(0) + pad));
    for (i, c) in s.components.iter().enumerate() {
        let mut pts: Vec<Pt> = c.pins().into_iter().map(|p| p.1).collect();
        pts.push(c.pos);
        let (lo, hi) = boxed(&pts, 1);
        groups.push(Group { lo, hi, parts: vec![i], wires: vec![], labels: vec![] });
    }
    for (i, w) in s.wires.iter().enumerate() {
        let (lo, hi) = boxed(&[w.a, w.b], 0);
        groups.push(Group { lo, hi, parts: vec![], wires: vec![i], labels: vec![] });
    }
    for (i, l) in s.labels.iter().enumerate() {
        groups.push(Group { lo: l.pos, hi: l.pos, parts: vec![], wires: vec![], labels: vec![i] });
    }
    // those whose boxes meet become one, until none do
    let mut k = 0;
    while k < groups.len() {
        let meets = |a: &Group, b: &Group| a.lo.0 <= b.hi.0 && b.lo.0 <= a.hi.0 && a.lo.1 <= b.hi.1 && b.lo.1 <= a.hi.1;
        match (k + 1..groups.len()).find(|j| meets(&groups[k], &groups[*j])) {
            Some(j) => {
                let b = groups.swap_remove(j);
                let a = &mut groups[k];
                (a.lo, a.hi) = ((a.lo.0.min(b.lo.0), a.lo.1.min(b.lo.1)), (a.hi.0.max(b.hi.0), a.hi.1.max(b.hi.1)));
                a.parts.extend(b.parts);
                a.wires.extend(b.wires);
                a.labels.extend(b.labels);
                // (grown, it may meet one before it)
                k = 0;
            }
            None => k += 1,
        }
    }
    groups.sort_by_key(|g| (g.lo.1, g.lo.0));
    let total: i32 = groups.iter().map(|g| g.hi.1 - g.lo.1 + ROW_GAP).sum();
    let wide = groups.iter().map(|g| g.hi.0 - g.lo.0).max().unwrap_or(0) + COLUMN_GAP;
    let columns = (1.6 * f64::from(total) / f64::from(wide)).sqrt().round().max(1.0);
    if columns < 2.0 {
        return;
    }
    let tall = (f64::from(total) / columns).ceil() as i32;
    let (mut x, mut y, mut widest) = (0, 0, 0);
    for g in groups {
        let (w, h) = (g.hi.0 - g.lo.0, g.hi.1 - g.lo.1);
        if y > 0 && y + h > tall + h / 2 {
            (x, y, widest) = (x + widest + COLUMN_GAP, 0, 0);
        }
        // (by even steps: the pins of the parts stay on the grid they were on)
        let by = ((x - g.lo.0) / 2 * 2, (y - g.lo.1) / 2 * 2);
        let to = |p: &mut Pt| *p = (p.0 + by.0, p.1 + by.1);
        g.parts.iter().for_each(|i| to(&mut s.components[*i].pos));
        g.wires.iter().for_each(|i| {
            to(&mut s.wires[*i].a);
            to(&mut s.wires[*i].b);
        });
        g.labels.iter().for_each(|i| to(&mut s.labels[*i].pos));
        y += h + ROW_GAP;
        widest = widest.max(w);
    }
}
