//! Two versions of a board compared (候補 J14): the parts, the copper net by net, the pours, holes, outline and rules, one by one, in
//! words, with the places to mark. Tracks are compared as copper, not as pieces: one cut in two is the same track.

use crate::drc::connectivity;
use crate::model::*;
use std::collections::BTreeMap;

/// A place on the board: a piece of copper, a ring (a via, a hole), or an outline.
#[derive(Clone, Debug, PartialEq)]
pub enum Mark {
    Track { side: Side, a: Point, b: Point, width: f64 },
    Ring { at: Point, diameter: f64 },
    Outline(Vec<Point>),
}

impl Mark {
    /// A point of it, to go to.
    pub fn at(&self) -> Point {
        match self {
            Mark::Track { a, b, .. } => Point::new((a.x + b.x) / 2.0, (a.y + b.y) / 2.0),
            Mark::Ring { at, .. } => *at,
            Mark::Outline(p) => {
                let n = p.len().max(1) as f64;
                Point::new(p.iter().map(|q| q.x).sum::<f64>() / n, p.iter().map(|q| q.y).sum::<f64>() / n)
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum What {
    PartAdded { value: String, footprint: String },
    PartRemoved { value: String, footprint: String },
    Value { from: String, to: String },
    Footprint { from: String, to: String },
    /// Left off now (true), or fitted again.
    Unfitted(bool),
    /// The own fields ("name=text, ...").
    Fields { from: String, to: String },
    /// The maker or the maker's part number.
    Mpn { from: String, to: String },
    /// The same footprint by name, with other pads.
    Pads,
    /// How far it went (mm), how it was turned (degrees) and whether it changed its face.
    Moved { by: f64, turned: i32, flipped: bool },
    /// A pad carries another net.
    PadNet { pin: String, from: String, to: String },
    /// The tracks (mm) and vias of a net ("" = on no net).
    Copper { net: String, added: f64, removed: f64, vias_added: usize, vias_removed: usize },
    Pour { net: String, side: Side, how: How },
    Holes { added: usize, removed: usize },
    Outline,
    /// The silkscreen's own texts and lines (not those of the parts).
    Silk { added: usize, removed: usize },
    Layers { from: usize, to: usize },
    /// A table of the board (by its name).
    Table(&'static str),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum How {
    Added,
    Removed,
    Changed,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Change {
    pub refdes: String,
    pub what: What,
    pub old: Vec<Mark>,
    pub new: Vec<Mark>,
}

/// Lengths and places closer than this (mm) are the same.
const SAME: f64 = 1e-3;

impl Change {
    /// Where to look: in the newer version when it is there, else in the older.
    pub fn at(&self) -> Option<Point> {
        self.new.first().or(self.old.first()).map(Mark::at)
    }

    /// '+' something came, '-' something went, '~' something is different.
    pub fn sign(&self) -> char {
        match &self.what {
            What::PartAdded { .. } | What::Pour { how: How::Added, .. } => '+',
            What::PartRemoved { .. } | What::Pour { how: How::Removed, .. } => '-',
            _ => '~',
        }
    }

    /// Does the text give amounts that came and went ("+3 −1")? Then the name it begins with, which may look like one ("+5V").
    pub fn amounts_after(&self) -> Option<&str> {
        match &self.what {
            What::Copper { net, .. } => Some(net),
            What::Holes { .. } | What::Silk { .. } => Some(""),
            _ => None,
        }
    }

    pub fn text(&self) -> String {
        let r = &self.refdes;
        let or_none = |s: &String| if s.is_empty() { "なし".to_string() } else { s.clone() };
        let counts = |a: usize, b: usize| match (a, b) {
            (a, 0) => format!("+{a}"),
            (0, b) => format!("−{b}"),
            (a, b) => format!("+{a} −{b}"),
        };
        match &self.what {
            What::PartAdded { value, footprint } => format!("{r} ({} {footprint}) を足した", or_none(value)),
            What::PartRemoved { value, footprint } => format!("{r} ({} {footprint}) を消した", or_none(value)),
            What::Value { from, to } => format!("{r} の値 {} → {}", or_none(from), or_none(to)),
            What::Footprint { from, to } => format!("{r} のフットプリント {} → {}", or_none(from), or_none(to)),
            What::Unfitted(true) => format!("{r} を「実装しない」にした"),
            What::Unfitted(false) => format!("{r} を実装することにした"),
            What::Mpn { from, to } => format!("{r} のメーカーの型番 {} → {}", or_none(from), or_none(to)),
            What::Fields { from, to } => format!("{r} の自由な欄 {} → {}", or_none(from), or_none(to)),
            What::Pads => format!("{r} のパッドの形が変わった (フットプリントの名前は同じ)"),
            What::Moved { by, turned, flipped } => {
                let mut v = vec![];
                if *by > SAME {
                    v.push(format!("{by:.2} mm 動かした"));
                }
                if *turned != 0 {
                    v.push(format!("{turned}° 回した"));
                }
                if *flipped {
                    v.push("反対の面に移した".into());
                }
                format!("{r} を {}", v.join("・"))
            }
            What::PadNet { pin, from, to } => format!("{r} の {pin} ピンのネット {} → {}", or_none(from), or_none(to)),
            What::Copper { net, added, removed, vias_added, vias_removed } => {
                let mut v = vec![];
                let lengths: Vec<String> = [('+', *added), ('−', *removed)].iter().filter(|(_, l)| *l > SAME).map(|(s, l)| format!("{s}{l:.1} mm")).collect();
                if !lengths.is_empty() {
                    v.push(format!("配線 {}", lengths.join(" ")));
                }
                if vias_added + vias_removed > 0 {
                    v.push(format!("ビア {} 個", counts(*vias_added, *vias_removed)));
                }
                format!("{}: {}", if net.is_empty() { "ネットなし" } else { net }, v.join("、"))
            }
            What::Pour { net, side, how } => {
                let did = match how {
                    How::Added => "を足した",
                    How::Removed => "を消した",
                    How::Changed => "の形か設定が変わった",
                };
                format!("{}の {} のベタ{did}", side.label(), if net.is_empty() { "ネットなし" } else { net })
            }
            What::Holes { added, removed } => format!("取り付け穴 {} 個", counts(*added, *removed)),
            What::Outline => "基板の外形が変わった".into(),
            What::Silk { added, removed } => format!("シルクの文字と線 {} 個", counts(*added, *removed)),
            What::Layers { from, to } => format!("層の数 {from} → {to}"),
            What::Table(name) => format!("{name}が変わった"),
        }
    }
}

fn near(a: Point, b: Point) -> bool {
    a.dist(b) <= SAME
}

/// The box round the pads of a part (its centre when it has none).
fn part_mark(b: &Board, p: &Part) -> Mark {
    let (mut lo, mut hi) = (p.pos, p.pos);
    for q in b.pads.iter().filter(|q| q.refdes == p.refdes) {
        let (w, h) = q.shape.size();
        lo = Point::new(lo.x.min(q.pos.x - w / 2.0), lo.y.min(q.pos.y - h / 2.0));
        hi = Point::new(hi.x.max(q.pos.x + w / 2.0), hi.y.max(q.pos.y + h / 2.0));
    }
    let m = 0.3;
    Mark::Outline(vec![Point::new(lo.x - m, lo.y - m), Point::new(hi.x + m, lo.y - m), Point::new(hi.x + m, hi.y + m), Point::new(lo.x - m, hi.y + m)])
}

/// The pads of a part in words that can be compared: how far each is from the part's centre along its own axes, and its size. (Without
/// the signs: a part turned or on the other face has the same.)
fn own_pads(b: &Board, p: &Part) -> Vec<String> {
    let odd = p.rot % 2 == 1;
    let r = |v: f64| (v.abs() * 100.0).round() as i64;
    let mut v: Vec<String> = b
        .pads
        .iter()
        .filter(|q| q.refdes == p.refdes)
        .map(|q| {
            let (at, size) = ((q.pos.x - p.pos.x, q.pos.y - p.pos.y), q.shape.size());
            let (at, size) = if odd { ((at.1, at.0), (size.1, size.0)) } else { (at, size) };
            format!("{} {} {} {} {} {}", q.pin, r(at.0), r(at.1), r(size.0), r(size.1), r(q.drill.unwrap_or(0.0)))
        })
        .collect();
    v.sort();
    v
}

/// What is different in `new` from `old`: the parts, the nets, the copper, then the board itself.
pub fn diff(old: &Board, new: &Board) -> Vec<Change> {
    let mut out = vec![];
    for p in old.parts.iter().filter(|p| !new.parts.iter().any(|q| q.refdes == p.refdes)) {
        out.push(Change { refdes: p.refdes.clone(), what: What::PartRemoved { value: p.value.clone(), footprint: p.footprint.clone() }, old: vec![part_mark(old, p)], new: vec![] });
    }
    for q in &new.parts {
        let Some(p) = old.parts.iter().find(|p| p.refdes == q.refdes) else {
            out.push(Change { refdes: q.refdes.clone(), what: What::PartAdded { value: q.value.clone(), footprint: q.footprint.clone() }, old: vec![], new: vec![part_mark(new, q)] });
            continue;
        };
        let mut add = |what: What| out.push(Change { refdes: q.refdes.clone(), what, old: vec![part_mark(old, p)], new: vec![part_mark(new, q)] });
        if p.value != q.value {
            add(What::Value { from: p.value.clone(), to: q.value.clone() });
        }
        if p.footprint != q.footprint {
            add(What::Footprint { from: p.footprint.clone(), to: q.footprint.clone() });
        } else if own_pads(old, p) != own_pads(new, q) {
            add(What::Pads);
        }
        if old.is_unfitted(&p.refdes) != new.is_unfitted(&q.refdes) {
            add(What::Unfitted(new.is_unfitted(&q.refdes)));
        }
        let mpn = |b: &Board| b.part_mpn.get(&q.refdes).map(|m| format!("{} {}", m.maker, m.number).trim().to_string()).unwrap_or_default();
        if mpn(old) != mpn(new) {
            add(What::Mpn { from: mpn(old), to: mpn(new) });
        }
        let own = |b: &Board| b.part_mpn.get(&q.refdes).map(|m| m.fields.iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join(", ")).unwrap_or_default();
        if own(old) != own(new) {
            add(What::Fields { from: own(old), to: own(new) });
        }
        let (by, turned, flipped) = (p.pos.dist(q.pos), (q.rot as i32 - p.rot as i32).rem_euclid(4) * 90, p.side != q.side);
        if by > SAME || turned != 0 || flipped {
            add(What::Moved { by, turned, flipped });
        }
    }
    for q in new.pads.iter().filter(|q| !q.refdes.is_empty()) {
        let Some(p) = old.pads.iter().find(|p| p.refdes == q.refdes && p.pin == q.pin).filter(|p| p.net != q.net) else { continue };
        let what = What::PadNet { pin: q.pin.clone(), from: p.net.clone(), to: q.net.clone() };
        // (a pin of several pads once)
        if !out.iter().any(|c| c.refdes == q.refdes && c.what == what) {
            let ring = |p: &Pad| Mark::Ring { at: p.pos, diameter: p.shape.size().0.max(p.shape.size().1) + 0.4 };
            out.push(Change { refdes: q.refdes.clone(), what, old: vec![ring(p)], new: vec![ring(q)] });
        }
    }
    out.extend(copper(old, new));
    out.extend(pours(old, new));
    let holes = |a: &Board, b: &Board| -> Vec<Mark> {
        let same = |h: &Hole, k: &Hole| near(h.pos, k.pos) && (h.drill - k.drill).abs() <= SAME && (h.slot - k.slot).abs() <= SAME && h.slot_v == k.slot_v;
        a.holes.iter().filter(|h| h.refdes.is_empty() && !b.holes.iter().any(|k| same(h, k))).map(|h| Mark::Ring { at: h.pos, diameter: h.drill.max(h.slot) + 0.4 }).collect()
    };
    let (gone, came) = (holes(old, new), holes(new, old));
    if !gone.is_empty() || !came.is_empty() {
        out.push(Change { refdes: String::new(), what: What::Holes { added: came.len(), removed: gone.len() }, old: gone, new: came });
    }
    if old.outline.len() != new.outline.len() || old.outline.iter().zip(&new.outline).any(|(a, b)| !near(*a, *b)) {
        out.push(Change { refdes: String::new(), what: What::Outline, old: vec![Mark::Outline(old.outline.clone())], new: vec![Mark::Outline(new.outline.clone())] });
    }
    let (gone, came) = (silk(old, new), silk(new, old));
    if !gone.is_empty() || !came.is_empty() {
        out.push(Change { refdes: String::new(), what: What::Silk { added: came.len(), removed: gone.len() }, old: gone, new: came });
    }
    if old.inner_layers != new.inner_layers {
        out.push(Change { refdes: String::new(), what: What::Layers { from: old.copper_layers().len(), to: new.copper_layers().len() }, old: vec![], new: vec![] });
    }
    fn differs<T: serde::Serialize>(a: &T, b: &T) -> bool {
        serde_json::to_value(a).ok() != serde_json::to_value(b).ok()
    }
    let tables = [
        ("設計ルール", differs(&old.rules, &new.rules)),
        ("ネットクラス", old.net_classes != new.net_classes || old.class_gaps != new.class_gaps),
        ("ネットの電流の表", old.net_currents != new.net_currents),
        ("差動ペア", differs(&old.diff_pairs, &new.diff_pairs)),
        ("禁止領域", old.keepouts != new.keepouts),
        ("層の構成", old.stackup != new.stackup || differs(&old.layer_stack, &new.layer_stack)),
        ("仕上げの設定", differs(&old.finish, &new.finish)),
        ("付箋", old.notes != new.notes),
    ];
    out.extend(tables.iter().filter(|t| t.1).map(|t| Change { refdes: String::new(), what: What::Table(t.0), old: vec![], new: vec![] }));
    out
}

/// The tracks and vias that only one of the versions has, net by net.
fn copper(old: &Board, new: &Board) -> Vec<Change> {
    type Net = (Vec<Mark>, Vec<Mark>);
    let mut nets: BTreeMap<String, Net> = BTreeMap::new();
    for (a, b, came) in [(old, new, false), (new, old, true)] {
        let conn = connectivity(a);
        let mut put = |net: Option<&str>, m: Mark| {
            let n = nets.entry(net.unwrap_or("").to_string()).or_default();
            if came { n.1.push(m) } else { n.0.push(m) }
        };
        for (i, t) in a.tracks.iter().enumerate() {
            let f = |p: Point| (p.x, p.y);
            let alike = b.tracks.iter().filter(|u| u.side == t.side && (u.width - t.width).abs() <= SAME).map(|u| (f(u.a), f(u.b)));
            for (p, q) in design_spec::spans::uncovered(f(t.a), f(t.b), alike, SAME, 2.0 * SAME) {
                put(conn.track_net(i), Mark::Track { side: t.side, a: Point::new(p.0, p.1), b: Point::new(q.0, q.1), width: t.width });
            }
        }
        for (k, v) in a.vias.iter().enumerate() {
            if !b.vias.iter().any(|w| near(v.pos, w.pos) && (v.diameter - w.diameter).abs() <= SAME && (v.drill - w.drill).abs() <= SAME) {
                put(conn.via_net(k), Mark::Ring { at: v.pos, diameter: v.diameter });
            }
        }
    }
    let length = |m: &[Mark]| m.iter().map(|m| if let Mark::Track { a, b, .. } = m { a.dist(*b) } else { 0.0 }).sum::<f64>();
    let vias = |m: &[Mark]| m.iter().filter(|m| matches!(m, Mark::Ring { .. })).count();
    nets.into_iter()
        .map(|(net, (gone, came))| Change {
            refdes: String::new(),
            what: What::Copper { net, added: length(&came), removed: length(&gone), vias_added: vias(&came), vias_removed: vias(&gone) },
            old: gone,
            new: came,
        })
        .collect()
}

/// The pours, matched by their net and layer in the order they are in.
fn pours(old: &Board, new: &Board) -> Vec<Change> {
    let key = |z: &Zone| (z.side, z.net.clone());
    let marks = |z: &Zone| z.region().iter().map(|r| Mark::Outline(r.outer.clone())).collect::<Vec<_>>();
    let mut left: Vec<&Zone> = old.zones.iter().collect();
    let text = |z: &Zone| serde_json::to_string(z).unwrap_or_default();
    // the ones that are as they were first, so that a pour more does not make all the others look changed
    let mut rest: Vec<&Zone> = vec![];
    for z in &new.zones {
        match left.iter().position(|o| text(o) == text(z)) {
            Some(i) => {
                left.remove(i);
            }
            None => rest.push(z),
        }
    }
    let mut out = vec![];
    for z in rest {
        let was = left.iter().position(|o| key(o) == key(z)).map(|i| left.remove(i));
        let how = if was.is_some() { How::Changed } else { How::Added };
        out.push(Change { refdes: String::new(), what: What::Pour { net: z.net.clone(), side: z.side, how }, old: was.map(marks).unwrap_or_default(), new: marks(z) });
    }
    out.extend(left.into_iter().map(|z| Change { refdes: String::new(), what: What::Pour { net: z.net.clone(), side: z.side, how: How::Removed }, old: marks(z), new: vec![] }));
    out
}

/// The texts and lines of the silkscreen that are of no part, in `a` and not in `b`.
fn silk(a: &Board, b: &Board) -> Vec<Mark> {
    let text = |t: &SilkText, u: &SilkText| t.side == u.side && near(t.pos, u.pos) && t.text == u.text && (t.rot, &t.art, t.invert, t.copper) == (u.rot, &u.art, u.invert, u.copper) && (t.height - u.height).abs() <= SAME;
    let line = |s: &SilkLine, u: &SilkLine| s.side == u.side && ((near(s.a, u.a) && near(s.b, u.b)) || (near(s.a, u.b) && near(s.b, u.a))) && (s.width - u.width).abs() <= SAME;
    let texts = a.texts.iter().filter(|t| t.refdes.is_empty() && !b.texts.iter().any(|u| text(t, u))).map(|t| Mark::Ring { at: t.pos, diameter: t.size().0.max(t.size().1) });
    let lines = a.silk.iter().filter(|s| s.refdes.is_empty() && !b.silk.iter().any(|u| line(s, u))).map(|s| Mark::Track { side: s.side, a: s.a, b: s.b, width: s.width });
    texts.chain(lines).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pad(b: &mut Board, r: &str, pin: &str, x: f64, y: f64, net: &str) {
        let mut p = Pad::new(Point::new(x, y), PadShape::Rect { w: 1.0, h: 0.6 }, None, Side::Top);
        (p.refdes, p.pin, p.net) = (r.into(), pin.into(), net.into());
        b.pads.push(p);
    }

    fn part(r: &str, x: f64, y: f64) -> Part {
        serde_json::from_value(serde_json::json!({ "refdes": r, "value": "10k", "footprint": "R_0805", "pos": { "x": x, "y": y }, "rot": 0, "side": "Top" })).unwrap()
    }

    fn board() -> Board {
        let mut b = Board::new("t", 30.0, 20.0);
        for (r, x, a, c) in [("R1", 5.0, "IN", "MID"), ("R2", 20.0, "MID", "GND")] {
            b.parts.push(part(r, x, 10.0));
            pad(&mut b, r, "1", x - 1.0, 10.0, a);
            pad(&mut b, r, "2", x + 1.0, 10.0, c);
        }
        b.tracks.push(Track { side: Side::Top, a: Point::new(6.0, 10.0), b: Point::new(19.0, 10.0), width: 0.25 });
        b.zones.push(Zone::new("GND", Side::Bottom, vec![Point::new(1.0, 1.0), Point::new(29.0, 1.0), Point::new(29.0, 19.0), Point::new(1.0, 19.0)]));
        b
    }

    fn texts(a: &Board, b: &Board) -> Vec<String> {
        diff(a, b).iter().map(Change::text).collect()
    }

    #[test]
    fn a_board_is_itself_and_a_track_in_pieces_is_the_same_track() {
        let a = board();
        assert!(diff(&a, &a).is_empty());
        let mut b = a.clone();
        b.tracks[0].a = Point::new(12.0, 10.0);
        b.tracks.push(Track { side: Side::Top, a: Point::new(12.0, 10.0), b: Point::new(6.0, 10.0), width: 0.25 });
        assert!(diff(&a, &b).is_empty(), "{:?}", texts(&a, &b));
    }

    #[test]
    fn parts_copper_and_pours_are_told_one_by_one() {
        let a = board();
        let mut b = a.clone();
        // R2 3 mm up, its track drawn again with a via, a pour more, a hole, a class
        b.parts[1].pos.y = 13.0;
        b.pads[2].pos.y = 13.0;
        b.pads[3].pos.y = 13.0;
        b.tracks[0].b = Point::new(16.0, 10.0);
        b.tracks.push(Track { side: Side::Top, a: Point::new(16.0, 10.0), b: Point::new(19.0, 13.0), width: 0.25 });
        b.vias.push(Via { pos: Point::new(16.0, 10.0), diameter: 0.6, drill: 0.3, net: String::new() });
        let mut z = b.zones[0].clone();
        z.side = Side::Top;
        b.zones.insert(0, z);
        b.holes.push(Hole::new(Point::new(3.0, 3.0), 3.2));
        b.net_classes.push(NetClass { name: "電源".into(), ..Default::default() });
        let t = texts(&a, &b);
        assert_eq!(t, ["R2 を 3.00 mm 動かした", "MID: 配線 +4.2 mm −3.0 mm、ビア +1 個", "表面の GND のベタを足した", "取り付け穴 +1 個", "ネットクラスが変わった"]);
        // the marks: the piece of the track that went, not all of it
        let c = diff(&a, &b).into_iter().find(|c| matches!(c.what, What::Copper { .. })).unwrap();
        assert!(c.old.len() == 1 && (c.old[0].at().x - 17.5).abs() < 1e-6, "{:?}", c.old);
        // backwards, what came went
        assert!(texts(&b, &a).contains(&"表面の GND のベタを消した".to_string()));
        // another net, another footprint, a part gone
        let mut b = a.clone();
        b.pads[3].net = "VCC".into();
        b.parts[0].footprint = "R_1206".into();
        let t = texts(&a, &b);
        assert!(t.contains(&"R2 の 2 ピンのネット GND → VCC".to_string()) && t.contains(&"R1 のフットプリント R_0805 → R_1206".to_string()) && t.len() == 2, "{t:?}");
        b.parts.remove(0);
        assert!(texts(&a, &b).contains(&"R1 (10k R_0805) を消した".to_string()));
    }

    #[test]
    fn a_turned_part_has_the_pads_it_had() {
        let a = board();
        let mut b = a.clone();
        b.parts[0].rot = 1;
        for (k, y) in [(0, 9.0), (1, 11.0)] {
            b.pads[k].pos = Point::new(5.0, y);
            b.pads[k].shape = PadShape::Rect { w: 0.6, h: 1.0 };
        }
        b.tracks.clear();
        let t = texts(&a, &b);
        assert!(t.contains(&"R1 を 90° 回した".to_string()) && !t.iter().any(|t| t.contains("パッドの形")), "{t:?}");
        b.pads[0].shape = PadShape::Rect { w: 0.6, h: 1.4 };
        assert!(texts(&a, &b).iter().any(|t| t.contains("パッドの形")));
    }
}
