//! What taking the schematic into the board will change (候補 Y2), one by one, before it is done: parts that come, go or get another value
//! or footprint, pads that go to another net, nets that only get another name. Each says how many tracks end on what it touches, and
//! each can be left out (`import_but`).

use crate::model::*;
use crate::netlist::{ImportReport, NetlistNet, NetlistPart};
use std::collections::{BTreeMap, BTreeSet, HashMap};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum What {
    Add { value: String, footprint: String },
    Remove { value: String, footprint: String },
    Value { from: String, to: String },
    Footprint { from: String, to: String },
    /// The library part behind a footprint of the board was changed (pads, outline, 3D shape): the parts that have it. Found by the
    /// caller, who has the library; `import_but` has nothing to do for it.
    Shape { footprint: String, parts: Vec<String> },
    /// A pin goes to another net ("" = no net).
    Net { pin: String, from: String, to: String },
    /// The same pins under another name: nothing to draw again. The pours and the rules of the net take the new name along.
    Rename { from: String, to: String, pins: usize },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Change {
    /// The part ("" for a net's name and a footprint's shape).
    pub refdes: String,
    pub what: What,
    /// Tracks that end on the pads this takes away, moves or gives to another net.
    pub tracks: usize,
    pub at: Option<Point>,
}

impl Change {
    /// The same change (whatever is drawn round it now).
    pub fn same(&self, other: &Change) -> bool {
        self.refdes == other.refdes && self.what == other.what
    }
}

/// The tracks with an end on one of the pads.
fn tracks_on<'a>(board: &Board, pads: impl Iterator<Item = &'a Pad>) -> usize {
    let mut on: BTreeSet<usize> = BTreeSet::new();
    for p in pads {
        let (w, h) = p.shape.size();
        let inside = |q: Point| (q.x - p.pos.x).abs() <= w / 2.0 + 1e-6 && (q.y - p.pos.y).abs() <= h / 2.0 + 1e-6;
        on.extend(board.tracks.iter().enumerate().filter(|(_, t)| (p.drill.is_some() || t.side == p.side) && (inside(t.a) || inside(t.b))).map(|(i, _)| i));
    }
    on.len()
}

/// The pin of the schematic whose net a pad carries (pins may have been traded: `swap`).
fn source(board: &Board, p: &Pad) -> String {
    board.pin_map.get(&p.refdes).and_then(|m| m.get(&p.pin)).cloned().unwrap_or_else(|| p.pin.clone())
}

/// What `netlist::import` would change on the board: the parts that go first, then the ones that come or change, then the nets.
pub fn changes(board: &Board, parts: &[NetlistPart], nets: &[NetlistNet]) -> Vec<Change> {
    let mut out: Vec<Change> = vec![];
    let pads_of = |r: &str| board.pads.iter().filter(|p| p.refdes == r).collect::<Vec<_>>();
    let on = |r: &str| tracks_on(board, pads_of(r).into_iter());
    for b in board.parts.iter().filter(|b| !parts.iter().any(|p| p.refdes == b.refdes)) {
        out.push(Change { refdes: b.refdes.clone(), what: What::Remove { value: b.value.clone(), footprint: b.footprint.clone() }, tracks: on(&b.refdes), at: Some(b.pos) });
    }
    for p in parts {
        let Some(b) = board.parts.iter().find(|b| b.refdes == p.refdes) else {
            out.push(Change { refdes: p.refdes.clone(), what: What::Add { value: p.value.clone(), footprint: p.footprint.clone() }, tracks: 0, at: None });
            continue;
        };
        if b.footprint != p.footprint {
            out.push(Change { refdes: p.refdes.clone(), what: What::Footprint { from: b.footprint.clone(), to: p.footprint.clone() }, tracks: on(&p.refdes), at: Some(b.pos) });
        }
        if b.value != p.value {
            out.push(Change { refdes: p.refdes.clone(), what: What::Value { from: b.value.clone(), to: p.value.clone() }, tracks: 0, at: Some(b.pos) });
        }
    }
    // the pins of the parts on both sides: (part, pin) → the net now, the net it is to have
    let wanted: HashMap<(&str, &str), &str> = nets.iter().flat_map(|n| n.pins.iter().map(move |(r, p)| ((r.as_str(), p.as_str()), n.name.as_str()))).collect();
    let mut pins: BTreeMap<(String, String), (String, String)> = BTreeMap::new();
    for p in board.pads.iter().filter(|p| parts.iter().any(|q| q.refdes == p.refdes) && board.parts.iter().any(|b| b.refdes == p.refdes)) {
        let want = wanted.get(&(p.refdes.as_str(), source(board, p).as_str())).copied().unwrap_or("");
        pins.entry((p.refdes.clone(), p.pin.clone())).or_insert_with(|| (p.net.clone(), want.to_string()));
    }
    let (mut now, mut then): (BTreeMap<&str, BTreeSet<_>>, BTreeMap<&str, BTreeSet<_>>) = Default::default();
    for (at, (from, to)) in &pins {
        now.entry(from).or_default().insert(at);
        then.entry(to).or_default().insert(at);
    }
    // the same pins, another name
    let renamed: BTreeMap<&str, &str> = now
        .iter()
        .filter(|(from, _)| !from.is_empty())
        .filter_map(|(from, set)| {
            let to = pins[*set.first()?].1.as_str();
            (!to.is_empty() && to != *from && then.get(to) == Some(set)).then_some((*from, to))
        })
        .collect();
    for (from, to) in &renamed {
        out.push(Change { refdes: String::new(), what: What::Rename { from: from.to_string(), to: to.to_string(), pins: now[from].len() }, tracks: 0, at: None });
    }
    for ((r, pin), (from, to)) in pins.iter().filter(|(_, (from, to))| from != to && renamed.get(from.as_str()) != Some(&to.as_str())) {
        let pads: Vec<&Pad> = board.pads.iter().filter(|p| p.refdes == *r && p.pin == *pin).collect();
        out.push(Change { refdes: r.clone(), what: What::Net { pin: pin.clone(), from: from.clone(), to: to.clone() }, tracks: tracks_on(board, pads.iter().copied()), at: pads.first().map(|p| p.pos) });
    }
    out
}

/// Gives nets other names everywhere the board keeps one outside its pads (all at once: two nets may trade names).
fn rename_nets(board: &mut Board, names: &BTreeMap<String, String>) {
    if names.is_empty() {
        return;
    }
    let new = |n: &mut String| {
        if let Some(to) = names.get(n.as_str()) {
            n.clone_from(to);
        }
    };
    board.zones.iter_mut().for_each(|z| new(&mut z.net));
    board.vias.iter_mut().for_each(|v| new(&mut v.net));
    board.net_classes.iter_mut().flat_map(|c| c.nets.iter_mut()).for_each(new);
    for d in &mut board.diff_pairs {
        new(&mut d.p);
        new(&mut d.n);
    }
    board.net_currents = std::mem::take(&mut board.net_currents)
        .into_iter()
        .map(|(mut n, a)| {
            new(&mut n);
            (n, a)
        })
        .collect();
}

/// Takes the netlist into the board but for the changes in `leave`: what they name stays as it is on the board.
pub fn import_but(board: &mut Board, parts: &[NetlistPart], nets: &[NetlistNet], leave: &[Change]) -> ImportReport {
    let left = |c: &Change| leave.iter().any(|l| l.same(c));
    let all = changes(board, parts, nets);
    let mut take: Vec<NetlistPart> = parts.to_vec();
    // the nets that pads keep: (part, pin) → net
    let mut keep: HashMap<(String, String), String> = HashMap::new();
    let mut names: BTreeMap<String, String> = BTreeMap::new();
    for c in &all {
        match (&c.what, left(c)) {
            (What::Rename { from, to, .. }, false) => {
                names.insert(from.clone(), to.clone());
            }
            (What::Rename { from, .. }, true) => keep.extend(board.pads.iter().filter(|p| p.net == *from).map(|p| ((p.refdes.clone(), p.pin.clone()), from.clone()))),
            (What::Net { pin, from, .. }, true) => {
                keep.insert((c.refdes.clone(), pin.clone()), from.clone());
            }
            (What::Add { .. }, true) => take.retain(|p| p.refdes != c.refdes),
            (What::Value { from, .. }, true) => take.iter_mut().filter(|p| p.refdes == c.refdes).for_each(|p| p.value.clone_from(from)),
            (What::Footprint { from, .. }, true) => take.iter_mut().filter(|p| p.refdes == c.refdes).for_each(|p| p.footprint.clone_from(from)),
            (What::Remove { value, footprint }, true) => {
                take.push(NetlistPart { refdes: c.refdes.clone(), value: value.clone(), footprint: footprint.clone() });
                keep.extend(board.pads.iter().filter(|p| p.refdes == c.refdes).map(|p| ((p.refdes.clone(), p.pin.clone()), p.net.clone())));
            }
            _ => {}
        }
    }
    // a net that is kept somewhere under its old name and renamed elsewhere: the kept pads go along with the copper they are on
    for net in keep.values_mut() {
        if let Some(to) = names.get(net) {
            net.clone_from(to);
        }
    }
    let rep = crate::netlist::take(board, &take, nets);
    for p in board.pads.iter_mut().filter(|p| !p.refdes.is_empty()) {
        if let Some(net) = keep.get(&(p.refdes.clone(), p.pin.clone())) {
            p.net.clone_from(net);
        }
    }
    rename_nets(board, &names);
    rep
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::netlist::{diff, import};

    fn part(r: &str, v: &str, f: &str) -> NetlistPart {
        NetlistPart { refdes: r.into(), value: v.into(), footprint: f.into() }
    }

    fn net(name: &str, pins: &[&str]) -> NetlistNet {
        NetlistNet { name: name.into(), pins: pins.iter().map(|p| p.split_once('.').map(|(r, n)| (r.to_string(), n.to_string())).unwrap()).collect() }
    }

    /// Three resistors on a board, a track on each pin of R3, a pour and a class on GND.
    fn board() -> (Board, Vec<NetlistPart>, Vec<NetlistNet>) {
        let parts = vec![part("R1", "10k", "R_0805"), part("R2", "1k", "R_0805"), part("R3", "1k", "R_0805")];
        let nets = vec![net("VCC", &["R1.1"]), net("MID", &["R1.2", "R2.1", "R3.1"]), net("GND", &["R2.2", "R3.2"])];
        let mut b = Board::new("t", 60.0, 40.0);
        import(&mut b, &parts, &nets);
        for (k, r) in ["R1", "R2", "R3"].iter().enumerate() {
            b.place_part(r, Point::new(10.0 + 12.0 * k as f64, 10.0), 0);
        }
        let at: Vec<Point> = b.pads.iter().filter(|p| p.refdes == "R3").map(|p| p.pos).collect();
        for p in at {
            b.tracks.push(Track { side: Side::Top, a: p, b: Point::new(p.x, p.y + 5.0), width: 0.25 });
        }
        b.net_classes.push(NetClass { name: "電源".into(), nets: vec!["GND".into()], ..Default::default() });
        b.net_currents.insert("GND".into(), 1.5);
        (b, parts, nets)
    }

    fn net_of(b: &Board, r: &str, pin: &str) -> String {
        b.pads.iter().find(|p| p.refdes == r && p.pin == pin).unwrap().net.clone()
    }

    #[test]
    fn nothing_changes_when_nothing_changed() {
        let (b, parts, nets) = board();
        assert_eq!(changes(&b, &parts, &nets), vec![]);
    }

    /// Everything at once: R3 goes (two tracks on it), R4 comes, R1 gets another value, R2 another footprint and its pin 2 another net.
    fn edited() -> (Vec<NetlistPart>, Vec<NetlistNet>) {
        (vec![part("R1", "22k", "R_0805"), part("R2", "1k", "R_0603"), part("R4", "5k", "R_0805")], vec![net("VCC", &["R1.1", "R2.2"]), net("MID", &["R1.2", "R2.1", "R4.1"]), net("GND", &["R4.2"])])
    }

    #[test]
    fn each_change_is_told_with_its_tracks() {
        let (b, _, _) = board();
        let (parts, nets) = edited();
        let c = changes(&b, &parts, &nets);
        let of = |r: &str| c.iter().filter(|c| c.refdes == r).collect::<Vec<_>>();
        assert!(matches!(of("R3")[..], [Change { what: What::Remove { .. }, tracks: 2, at: Some(_), .. }]), "{c:?}");
        assert!(matches!(of("R4")[..], [Change { what: What::Add { .. }, tracks: 0, .. }]), "{c:?}");
        assert!(matches!(&of("R1")[..], [Change { what: What::Value { from, to }, .. }] if from == "10k" && to == "22k"), "{c:?}");
        assert!(matches!(&of("R2")[..], [Change { what: What::Footprint { .. }, .. }, Change { what: What::Net { pin, from, to }, .. }] if pin == "2" && from == "GND" && to == "VCC"), "{c:?}");
        assert_eq!(c.len(), 5);
    }

    #[test]
    fn taking_all_is_the_schematic_and_leaving_all_is_the_board() {
        let (b, _, _) = board();
        let (parts, nets) = edited();
        let mut all = b.clone();
        import_but(&mut all, &parts, &nets, &[]);
        assert!(diff(&all, &parts, &nets).is_empty());
        assert_eq!(changes(&all, &parts, &nets), vec![]);
        let mut none = b.clone();
        let c = changes(&b, &parts, &nets);
        import_but(&mut none, &parts, &nets, &c);
        let as_json = |b: &Board| {
            let mut pads: Vec<String> = b.pads.iter().map(|p| serde_json::to_string(p).unwrap()).collect();
            pads.sort();
            let mut parts: Vec<String> = b.parts.iter().map(|p| serde_json::to_string(p).unwrap()).collect();
            parts.sort();
            (pads, parts, b.tracks.len(), serde_json::to_string(&b.net_classes).unwrap())
        };
        assert_eq!(as_json(&none), as_json(&b), "nothing was taken");
    }

    /// Any one change left out: that one is what still differs afterwards, and nothing else.
    #[test]
    fn one_left_out_is_the_one_that_still_differs() {
        let (b, _, _) = board();
        let (parts, nets) = edited();
        let c = changes(&b, &parts, &nets);
        for x in &c {
            let mut one = b.clone();
            import_but(&mut one, &parts, &nets, std::slice::from_ref(x));
            let left = changes(&one, &parts, &nets);
            assert!(left.len() == 1 && left[0].same(x), "{x:?} left {left:?}");
        }
    }

    #[test]
    fn a_net_with_another_name_takes_its_pour_and_rules_along() {
        let (mut b, parts, _) = board();
        b.vias.push(Via { pos: Point::new(5.0, 5.0), diameter: 0.8, drill: 0.4, net: "GND".into() });
        // GND → 0V, and MID and VCC trade names
        let nets = vec![net("MID", &["R1.1"]), net("VCC", &["R1.2", "R2.1", "R3.1"]), net("0V", &["R2.2", "R3.2"])];
        let c = changes(&b, &parts, &nets);
        assert!(c.len() == 3 && c.iter().all(|c| matches!(c.what, What::Rename { .. }) && c.tracks == 0), "{c:?}");
        let mut all = b.clone();
        import(&mut all, &parts, &nets);
        assert_eq!((net_of(&all, "R3", "2").as_str(), net_of(&all, "R3", "1").as_str(), net_of(&all, "R1", "1").as_str()), ("0V", "VCC", "MID"));
        assert_eq!((all.vias[0].net.as_str(), all.net_classes[0].nets[0].as_str(), all.net_currents.get("0V")), ("0V", "0V", Some(&1.5)));
        // the name of GND left as it is: its pads and its rules agree still
        let gnd: Vec<Change> = c.iter().filter(|c| matches!(&c.what, What::Rename { from, .. } if from == "GND")).cloned().collect();
        import_but(&mut b, &parts, &nets, &gnd);
        assert_eq!((net_of(&b, "R3", "2").as_str(), b.vias[0].net.as_str(), net_of(&b, "R3", "1").as_str()), ("GND", "GND", "VCC"));
    }

    /// Two nets that become one, and one that is split, are other circuits, not other names.
    #[test]
    fn joining_and_splitting_are_not_names() {
        let (b, parts, _) = board();
        let joined = vec![net("MID", &["R1.1", "R1.2", "R2.1", "R3.1"]), net("GND", &["R2.2", "R3.2"])];
        let c = changes(&b, &parts, &joined);
        assert!(matches!(&c[..], [Change { refdes, what: What::Net { from, to, .. }, .. }] if refdes == "R1" && from == "VCC" && to == "MID"), "{c:?}");
        let split = vec![net("VCC", &["R1.1"]), net("MID", &["R1.2", "R2.1"]), net("NEW", &["R3.1"]), net("GND", &["R2.2", "R3.2"])];
        let c = changes(&b, &parts, &split);
        assert!(matches!(&c[..], [Change { refdes, what: What::Net { to, .. }, tracks: 1, .. }] if refdes == "R3" && to == "NEW"), "{c:?}");
    }
}
