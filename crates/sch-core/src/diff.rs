//! Two versions of a schematic compared (候補 J14): what came, went or changed, one by one, in words, with the places to mark on the
//! older and the newer sheet. What changes the circuit (parts, values, connections) is kept apart from what is only drawn otherwise.

use crate::*;
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// A place on a sheet: a line, or the box round a part.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mark {
    Line(Pt, Pt),
    Box(Pt, Pt),
}

#[derive(Clone, Debug, PartialEq)]
pub enum What {
    PartAdded { value: String },
    PartRemoved { value: String },
    /// The same part under another reference designator.
    PartRenamed { from: String },
    Value { from: String, to: String },
    Footprint { from: String, to: String },
    /// Another kind of part, or another library symbol or model.
    Model,
    /// Left off now (true), or fitted again.
    Unfitted(bool),
    /// The own fields ("name=text, ...").
    Fields { from: String, to: String },
    /// The maker or the maker's part number.
    Mpn { from: String, to: String },
    /// Something else of the part: its heat data, whether it is only for the simulation, the shops' numbers.
    Settings,
    Moved,
    /// A pin left one net for another (in words, `net_words`).
    Pin { pin: String, from: String, to: String },
    NetRenamed { from: String, to: String },
    /// Wires, bus lines and labels drawn or taken away.
    Drawing { added: usize, removed: usize },
    /// A table of the schematic (by its name).
    Table(&'static str),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Change {
    /// The part, as it is called in the newer version ("" when it is about none).
    pub refdes: String,
    pub what: What,
    /// The places, each with its sheet: in the older version, and in the newer one.
    pub old: Vec<(usize, Mark)>,
    pub new: Vec<(usize, Mark)>,
}

impl Change {
    /// Does it change the circuit (or the parts to buy), not only the drawing?
    pub fn electrical(&self) -> bool {
        !matches!(self.what, What::Moved | What::Drawing { .. } | What::Table(_))
    }

    /// '+' something came, '-' something went, '~' something is different.
    pub fn sign(&self) -> char {
        match &self.what {
            What::PartAdded { .. } => '+',
            What::PartRemoved { .. } => '-',
            _ => '~',
        }
    }

    pub fn text(&self) -> String {
        let r = &self.refdes;
        let or_none = |s: &String| if s.is_empty() { "なし".to_string() } else { s.clone() };
        match &self.what {
            What::PartAdded { value } if value.is_empty() => format!("{r} を足した"),
            What::PartAdded { value } => format!("{r} ({value}) を足した"),
            What::PartRemoved { value } if value.is_empty() => format!("{r} を消した"),
            What::PartRemoved { value } => format!("{r} ({value}) を消した"),
            What::PartRenamed { from } => format!("部品番号 {from} → {r}"),
            What::Value { from, to } => format!("{r} の値 {} → {}", or_none(from), or_none(to)),
            What::Footprint { from, to } => format!("{r} のフットプリント {} → {}", or_none(from), or_none(to)),
            What::Model => format!("{r} の部品の種類かモデルが変わった"),
            What::Unfitted(true) => format!("{r} を「実装しない」にした"),
            What::Unfitted(false) => format!("{r} を実装することにした"),
            What::Mpn { from, to } => format!("{r} のメーカーの型番 {} → {}", or_none(from), or_none(to)),
            What::Fields { from, to } => format!("{r} の自由な欄 {} → {}", or_none(from), or_none(to)),
            What::Settings => format!("{r} の設定 (熱・店の番号など) が変わった"),
            What::Moved => format!("{r} を動かした"),
            What::Pin { pin, from, to } => format!("{r} の {pin} ピンのつながり: {from} → {to}"),
            What::NetRenamed { from, to } => format!("ネットの名前 {from} → {to}"),
            What::Drawing { added, removed: 0 } => format!("線・ラベル・電源の記号: {added} か所を描いた"),
            What::Drawing { added: 0, removed } => format!("線・ラベル・電源の記号: {removed} か所を消した"),
            What::Drawing { added, removed } => format!("線・ラベル・電源の記号: {added} か所を描き、{removed} か所を消した"),
            What::Table(name) => format!("{name}が変わった"),
        }
    }
}

/// What is drawn on sheet `k`.
struct Page<'a> {
    parts: &'a [Component],
    wires: &'a [Wire],
    buses: &'a [Wire],
    labels: &'a [Label],
}

fn page(s: &Schematic, k: usize) -> Page<'_> {
    match s.sheets.get(k).filter(|_| k != s.active_sheet) {
        Some(p) => Page { parts: &p.components, wires: &p.wires, buses: &p.buses, labels: &p.labels },
        None if k == s.active_sheet => Page { parts: &s.components, wires: &s.wires, buses: &s.buses, labels: &s.labels },
        None => Page { parts: &[], wires: &[], buses: &[], labels: &[] },
    }
}

/// The box round a part: its pins, and a little more.
fn part_box(c: &Component) -> Mark {
    let (mut lo, mut hi) = (c.pos, c.pos);
    for (_, p) in c.pins() {
        lo = (lo.0.min(p.0), lo.1.min(p.1));
        hi = (hi.0.max(p.0), hi.1.max(p.1));
    }
    Mark::Box((lo.0 - 1, lo.1 - 1), (hi.0 + 1, hi.1 + 1))
}

fn parts(s: &Schematic) -> Vec<(usize, &Component)> {
    (0..s.sheet_count()).flat_map(|k| page(s, k).parts.iter().map(move |c| (k, c))).filter(|(_, c)| !c.kind.is_power_symbol()).collect()
}

/// A net in words: its name, or for one without a name a pin of it other than `but`; a pin alone is connected to nothing.
fn net_words(n: &Net, but: (&str, &str)) -> String {
    let other = n.pins.iter().find(|p| (p.refdes.as_str(), p.pin.as_str()) != but);
    match other {
        _ if !n.name.starts_with("N$") => n.name.clone(),
        Some(p) => format!("{}.{} への線", p.refdes, p.pin),
        None => "未接続".into(),
    }
}

/// What is different in `new` from `old`: the parts, the connections, then the drawing and the tables.
pub fn diff(old: &Schematic, new: &Schematic) -> Vec<Change> {
    let mut out = vec![];
    let (was, now) = (parts(old), parts(new));
    // (the gates of one IC are placed one by one under one name)
    let find = |list: &[(usize, &Component)], of: &Component| list.iter().position(|(_, c)| c.refdes == of.refdes && c.unit().0 == of.unit().0);
    let gone: Vec<usize> = (0..was.len()).filter(|&i| find(&now, was[i].1).is_none()).collect();
    let mut came: Vec<usize> = (0..now.len()).filter(|&i| find(&was, now[i].1).is_none()).collect();
    // the part in the same place with everything but its name: renamed (old name → new name)
    let mut names: HashMap<&str, &str> = HashMap::new();
    let mut pairs: Vec<(usize, usize)> = was.iter().enumerate().filter_map(|(i, (_, c))| Some((i, find(&now, c)?))).collect();
    for i in gone {
        let (k, c) = was[i];
        let twin = came.iter().position(|&j| now[j].0 == k && now[j].1.pos == c.pos && now[j].1.kind == c.kind && now[j].1.value == c.value);
        match twin {
            Some(t) => {
                let j = came.remove(t);
                names.insert(&c.refdes, &now[j].1.refdes);
                out.push(Change { refdes: now[j].1.refdes.clone(), what: What::PartRenamed { from: c.refdes.clone() }, old: vec![(k, part_box(c))], new: vec![(now[j].0, part_box(now[j].1))] });
                pairs.push((i, j));
            }
            None => out.push(Change { refdes: c.refdes.clone(), what: What::PartRemoved { value: c.value.clone() }, old: vec![(k, part_box(c))], new: vec![] }),
        }
    }
    for j in came {
        let (k, c) = now[j];
        out.push(Change { refdes: c.refdes.clone(), what: What::PartAdded { value: c.value.clone() }, old: vec![], new: vec![(k, part_box(c))] });
    }
    let mut moved = vec![];
    for &(i, j) in &pairs {
        let ((ka, a), (kb, b)) = (was[i], now[j]);
        let mut add = |what: What| out.push(Change { refdes: b.refdes.clone(), what, old: vec![(ka, part_box(a))], new: vec![(kb, part_box(b))] });
        if a.value != b.value {
            add(What::Value { from: a.value.clone(), to: b.value.clone() });
        }
        if a.footprint != b.footprint {
            add(What::Footprint { from: a.footprint.clone(), to: b.footprint.clone() });
        }
        if a.kind != b.kind || a.custom != b.custom || a.pin_names != b.pin_names || a.sub != b.sub {
            add(What::Model);
        }
        if a.dnp != b.dnp {
            add(What::Unfitted(b.dnp));
        }
        let mpn = |c: &Component| format!("{} {}", c.maker, c.mpn).trim().to_string();
        if mpn(a) != mpn(b) {
            add(What::Mpn { from: mpn(a), to: mpn(b) });
        }
        if a.filled_fields() != b.filled_fields() {
            let show = |c: &Component| c.filled_fields().iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join(", ");
            add(What::Fields { from: show(a), to: show(b) });
        }
        // the rest: the part as it was, with what is looked at above and its place taken from the newer one
        let mut rest = a.clone();
        (rest.refdes, rest.value, rest.footprint) = (b.refdes.clone(), b.value.clone(), b.footprint.clone());
        (rest.kind, rest.custom, rest.pin_names, rest.sub) = (b.kind, b.custom.clone(), b.pin_names.clone(), b.sub.clone());
        (rest.pos, rest.rot) = (b.pos, b.rot);
        (rest.dnp, rest.maker, rest.mpn, rest.fields) = (b.dnp, b.maker.clone(), b.mpn.clone(), b.fields.clone());
        if serde_json::to_value(&rest).ok() != serde_json::to_value(b).ok() {
            add(What::Settings);
        }
        if (ka, a.pos, a.rot) != (kb, b.pos, b.rot) {
            moved.push(Change { refdes: b.refdes.clone(), what: What::Moved, old: vec![(ka, part_box(a))], new: vec![(kb, part_box(b))] });
        }
    }
    out.extend(connections(old, new, &names, &was, &now));
    out.extend(moved);
    for k in 0..old.sheet_count().max(new.sheet_count()) {
        out.extend(drawing(&page(old, k), &page(new, k), k));
    }
    let tables = [
        ("設計の要件の表", old.requirements != new.requirements),
        ("図枠 (題名・版・日付)", old.title_block != new.title_block),
        ("ネットの電流の表", old.net_currents != new.net_currents),
        ("差動ペアの表", old.diff_pairs != new.diff_pairs),
        ("「つながない」の印", old.no_connects != new.no_connects),
        ("ADC の測定の表", old.adc_measures != new.adc_measures),
        ("付箋", old.notes != new.notes),
    ];
    out.extend(tables.iter().filter(|t| t.1).map(|t| Change { refdes: String::new(), what: What::Table(t.0), old: vec![], new: vec![] }));
    out
}

/// The pins that went to another net, and the nets with another name. Nets are told by the pins on them, not by their names (the
/// numbers of the nets without a name change with every wire); `names`: the parts renamed.
fn connections(old: &Schematic, new: &Schematic, names: &HashMap<&str, &str>, was: &[(usize, &Component)], now: &[(usize, &Component)]) -> Vec<Change> {
    type Pin = (String, String);
    let (a, b) = (netlist::extract(old), netlist::extract(new));
    let pins = |n: &Net, old: bool| -> BTreeSet<Pin> {
        n.pins.iter().map(|p| (if old { names.get(p.refdes.as_str()).map_or(p.refdes.clone(), |r| r.to_string()) } else { p.refdes.clone() }, p.pin.clone())).collect()
    };
    let (sa, sb): (Vec<_>, Vec<_>) = (a.iter().map(|n| pins(n, true)).collect(), b.iter().map(|n| pins(n, false)).collect());
    let in_new: BTreeMap<&Pin, usize> = sb.iter().enumerate().flat_map(|(j, s)| s.iter().map(move |p| (p, j))).collect();
    // each net is the one of the newer version that has the most of its pins, one to one; the same name decides between equals
    let mut shared: BTreeMap<(usize, usize), usize> = BTreeMap::new();
    for (i, s) in sa.iter().enumerate() {
        for j in s.iter().filter_map(|p| in_new.get(p)) {
            *shared.entry((i, *j)).or_default() += 1;
        }
    }
    let mut order: Vec<((usize, usize), usize)> = shared.into_iter().collect();
    order.sort_by_key(|((i, j), n)| (std::cmp::Reverse(*n), a[*i].name != b[*j].name, *i, *j));
    let (mut to, mut taken) = (vec![None; a.len()], vec![false; b.len()]);
    for ((i, j), _) in order {
        if to[i].is_none() && !taken[j] {
            (to[i], taken[j]) = (Some(j), true);
        }
    }
    let at = |list: &[(usize, &Component)], r: &str| list.iter().find(|(_, c)| c.refdes == r).map(|(k, c)| (*k, part_box(c))).into_iter().collect::<Vec<_>>();
    let before = |r: &str| names.iter().find(|(_, n)| **n == r).map_or(r.to_string(), |(o, _)| o.to_string());
    let mut out = vec![];
    for (i, s) in sa.iter().enumerate() {
        if let Some(j) = to[i]
            && a[i].name != b[j].name
            && !(a[i].name.starts_with("N$") && b[j].name.starts_with("N$"))
        {
            let show = |n: &Net| if n.name.starts_with("N$") { "(名前なし)".to_string() } else { n.name.clone() };
            out.push(Change { refdes: String::new(), what: What::NetRenamed { from: show(&a[i]), to: show(&b[j]) }, old: vec![], new: vec![] });
        }
        for p in s {
            let Some(&j) = in_new.get(p).filter(|j| to[i] != Some(**j)) else { continue };
            let o = before(&p.0);
            let (from, to) = (net_words(&a[i], (&o, &p.1)), net_words(&b[j], (&p.0, &p.1)));
            out.push(Change { refdes: p.0.clone(), what: What::Pin { pin: p.1.clone(), from, to }, old: at(was, &o), new: at(now, &p.0) });
        }
    }
    out
}

/// The wires, bus lines and labels of one sheet that are only in one of the versions.
fn drawing(a: &Page, b: &Page, k: usize) -> Option<Change> {
    let f = |p: Pt| (p.0 as f64, p.1 as f64);
    let i = |p: (f64, f64)| (p.0.round() as i32, p.1.round() as i32);
    let only = |x: &[Wire], y: &[Wire]| -> Vec<(usize, Mark)> {
        x.iter().flat_map(|w| design_spec::spans::uncovered(f(w.a), f(w.b), y.iter().map(|v| (f(v.a), f(v.b))), 1e-6, 1e-6)).map(|(p, q)| (k, Mark::Line(i(p), i(q)))).collect()
    };
    let words = |x: &[Label], y: &[Label]| -> Vec<(usize, Mark)> { x.iter().filter(|l| !y.contains(l)).map(|l| (k, Mark::Box((l.pos.0 - 1, l.pos.1 - 1), (l.pos.0 + 1, l.pos.1 + 1)))).collect() };
    let grounds = |x: &[Component], y: &[Component]| -> Vec<(usize, Mark)> {
        let same = |a: &Component, b: &Component| a.kind == b.kind && a.pos == b.pos && a.rot == b.rot && a.value == b.value;
        x.iter().filter(|c| c.kind.is_power_symbol() && !y.iter().any(|d| same(c, d))).map(|c| (k, part_box(c))).collect()
    };
    let of = |x: &Page, y: &Page| [only(x.wires, y.wires), only(x.buses, y.buses), words(x.labels, y.labels), grounds(x.parts, y.parts)].concat();
    let (old, new) = (of(a, b), of(b, a));
    (!old.is_empty() || !new.is_empty()).then(|| Change { refdes: String::new(), what: What::Drawing { added: new.len(), removed: old.len() }, old, new })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn part(r: &str, kind: Kind, value: &str, pos: Pt) -> Component {
        let json = serde_json::json!({ "refdes": r, "kind": kind, "value": value, "pos": pos, "rot": 0 });
        serde_json::from_value(json).unwrap()
    }

    fn wire(a: Pt, b: Pt) -> Wire {
        Wire { a, b }
    }

    /// V1 - R1 - R2, and C1 beside R2.
    fn divider() -> Schematic {
        Schematic {
            components: vec![part("R1", Kind::Resistor, "10k", (0, 0)), part("R2", Kind::Resistor, "10k", (10, 0)), part("C1", Kind::Capacitor, "100n", (10, 10))],
            wires: vec![wire((2, 0), (8, 0)), wire((8, 0), (8, 10))],
            labels: vec![Label { pos: (-2, 0), text: "VIN".into() }, Label { pos: (12, 0), text: "GND".into() }, Label { pos: (12, 10), text: "GND".into() }],
            ..Default::default()
        }
    }

    fn texts(a: &Schematic, b: &Schematic, electrical: bool) -> Vec<String> {
        diff(a, b).iter().filter(|c| c.electrical() == electrical).map(Change::text).collect()
    }

    #[test]
    fn what_changes_the_circuit_is_told_from_the_drawing() {
        let a = divider();
        assert!(diff(&a, &a).is_empty());
        // a wire in two pieces is the same drawing; moved with its wires, a part is the same circuit
        let mut b = a.clone();
        b.wires[0] = wire((8, 0), (5, 0));
        b.wires.push(wire((2, 0), (5, 0)));
        assert!(diff(&a, &b).is_empty());
        b.components[2].pos = (10, 20);
        b.wires[1] = wire((8, 0), (8, 20));
        b.labels[2].pos = (12, 20);
        assert!(texts(&a, &b, true).is_empty(), "{:?}", texts(&a, &b, true));
        assert_eq!(texts(&a, &b, false).len(), 2, "moved, and the drawing");
        // a value, a footprint, a part more, one fewer
        let mut b = a.clone();
        b.components[0].value = "22k".into();
        b.components[1].footprint = "R_1206".into();
        b.components.remove(2);
        b.components.push(part("D1", Kind::Diode, "1N4148", (40, 0)));
        let t = texts(&a, &b, true);
        assert!(t.contains(&"R1 の値 10k → 22k".to_string()) && t.iter().any(|t| t.contains("R_1206")) && t.contains(&"C1 (100n) を消した".to_string()) && t.contains(&"D1 (1N4148) を足した".to_string()) && t.len() == 4, "{t:?}");
    }

    #[test]
    fn nets_are_followed_by_their_pins() {
        let a = divider();
        // C1 taken off the middle: its pin, and only that, went
        let mut b = a.clone();
        b.wires.pop();
        assert_eq!(texts(&a, &b, true), ["C1 の 1 ピンのつながり: R1.2 への線 → 未接続"]);
        // the middle gets a name: only the name
        let mut b = a.clone();
        b.labels.push(Label { pos: (8, 0), text: "MID".into() });
        assert_eq!(texts(&a, &b, true), ["ネットの名前 (名前なし) → MID"]);
        // the middle put on VIN: one of the two nets is gone into the other, pin by pin
        let mut b = a.clone();
        b.labels.push(Label { pos: (8, 0), text: "VIN".into() });
        let t = texts(&a, &b, true);
        assert!(t.iter().any(|t| t.starts_with("R1 の 1 ピン")), "{t:?}");
        // another number for a part is that, not a part less and a part more, and its pins are where they were
        let mut b = a.clone();
        b.components[1].refdes = "R7".into();
        assert_eq!(texts(&a, &b, true), ["部品番号 R2 → R7"]);
    }

    #[test]
    fn the_sheets_are_compared_one_by_one() {
        let mut a = divider();
        a.add_sheet();
        let mut b = a.clone();
        b.switch_sheet(1);
        b.components.push(part("R9", Kind::Resistor, "1k", (0, 0)));
        b.switch_sheet(0);
        let d = diff(&a, &b);
        assert!(d.len() == 1 && d[0].new[0].0 == 1, "{d:?}");
        // the sheet being edited is no difference
        b = a.clone();
        b.switch_sheet(1 - a.active_sheet);
        assert!(diff(&a, &b).is_empty());
    }
}
