//! Making a child sheet of a part of the sheet being edited (Altium's "Create Sheet Symbol From Sheet", KiCad's "Create hierarchical
//! sheet from selection"): the chosen parts and the wires between them move to a new sheet, which a sheet symbol stands for in their
//! old place, so the nets are the same as before.
//!
//! - A net the moved parts share with what stays (a point where both touch, or a label name also used elsewhere) becomes a port of the
//!   new sheet: named after a label on the net, else `P1`, `P2`, ...; on the right of the symbol when the net leaves the moved parts on
//!   their right. In the new sheet the port sits on the first point where the net left, and a label of the port's name on each other
//!   one; in the old sheet a label of the same name sits on each of those points and on the symbol's pin.
//! - A power net (a ground or power symbol on it) needs no port: a power symbol is put on each point where it left.
//! - The result is checked: the parts' pins must be on the same nets as before (in the flat sheet). If not, nothing changes.

use crate::netlist::point_nets;
use crate::*;
use std::collections::{BTreeMap, HashMap, HashSet};

/// What went into the new sheet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChildSheet {
    /// The number of the new sheet.
    pub sheet: usize,
    /// The sheet symbol that stands for it on the sheet being edited (its index there).
    pub symbol: usize,
    /// The ports made, in order.
    pub ports: Vec<String>,
}

impl Schematic {
    /// Moves parts `comps`, wires `wires` and labels `labels` of the sheet being edited to a new sheet and puts its symbol in their place
    /// (see the module). A wire both of whose ends lie on what moves goes too, and a label that only what moves touches. `Err` with the
    /// reason (in Japanese, for the status line) when it cannot be done; then nothing has changed.
    pub fn make_child_sheet(&mut self, comps: &[usize], wires: &[usize], labels: &[usize]) -> Result<ChildSheet, String> {
        if !self.sheets.is_empty() && self.child_sheets().contains(&self.active_sheet) {
            return Err("子シートの中の部品は、さらに子シートにはできません (上のシートで使ってください)".into());
        }
        let comps: Vec<usize> = {
            let mut v: Vec<usize> = comps.iter().copied().filter(|&i| i < self.components.len()).collect();
            v.sort_unstable();
            v.dedup();
            v
        };
        if comps.iter().any(|&i| self.components[i].sub.is_some()) {
            return Err("シートの記号 (箱) は子シートに入れられません。箱を選ばずにやり直してください".into());
        }
        if !comps.iter().any(|&i| !self.components[i].kind.is_power_symbol()) {
            return Err("部品を選んでから使ってください".into());
        }
        let before = self.clone();
        match self.try_make_child_sheet(&comps, wires, labels) {
            Ok(r) => Ok(r),
            Err(e) => {
                *self = before;
                Err(e)
            }
        }
    }

    fn try_make_child_sheet(&mut self, comps: &[usize], wires: &[usize], labels: &[usize]) -> Result<ChildSheet, String> {
        let before_nets = pin_partition(self);
        let in_comps: HashSet<usize> = comps.iter().copied().collect();
        // the wires: the chosen ones, and every run of joined wires that touches a moving pin and no pin that stays (a wire between
        // two moving parts, a stub out to a label)
        let mut in_wires: HashSet<usize> = wires.iter().copied().filter(|&i| i < self.wires.len()).collect();
        let pins_moving: HashSet<Pt> = comps.iter().flat_map(|&i| self.components[i].pins().into_iter().map(|p| p.1)).collect();
        let pins_staying: HashSet<Pt> = (0..self.components.len()).filter(|i| !comps.contains(i)).flat_map(|i| self.components[i].pins().into_iter().map(|p| p.1)).collect();
        {
            let ws = &self.wires;
            let n = ws.len();
            let mut root: Vec<usize> = (0..n).collect();
            fn find(r: &mut [usize], i: usize) -> usize {
                let mut i = i;
                while r[i] != i {
                    r[i] = r[r[i]];
                    i = r[i];
                }
                i
            }
            let touch = |a: &Wire, b: &Wire| on_segment(a.a, b.a, b.b) || on_segment(a.b, b.a, b.b) || on_segment(b.a, a.a, a.b) || on_segment(b.b, a.a, a.b);
            for i in 0..n {
                for j in i + 1..n {
                    if !in_wires.contains(&i) && !in_wires.contains(&j) && touch(&ws[i], &ws[j]) {
                        let (a, b) = (find(&mut root, i), find(&mut root, j));
                        root[a] = b;
                    }
                }
            }
            let hits = |w: &Wire, pins: &HashSet<Pt>| pins.iter().any(|&p| on_segment(p, w.a, w.b));
            let mut runs: BTreeMap<usize, (bool, bool, Vec<usize>)> = BTreeMap::new();
            for (i, w) in ws.iter().enumerate() {
                if in_wires.contains(&i) {
                    continue;
                }
                let r = find(&mut root, i);
                let e = runs.entry(r).or_default();
                e.0 |= hits(w, &pins_moving);
                e.1 |= hits(w, &pins_staying);
                e.2.push(i);
            }
            for (_, (moving, staying, ws)) in runs {
                if moving && !staying {
                    in_wires.extend(ws);
                }
            }
        }
        let on_moving = |s: &Schematic, p: Pt, in_wires: &HashSet<usize>| pins_moving.contains(&p) || in_wires.iter().any(|&i| on_segment(p, s.wires[i].a, s.wires[i].b));
        let pins_kept: HashSet<Pt> = (0..self.components.len()).filter(|i| !in_comps.contains(i)).flat_map(|i| self.components[i].pins().into_iter().map(|p| p.1)).collect();
        let on_kept_geom = |s: &Schematic, p: Pt| pins_kept.contains(&p) || (0..s.wires.len()).any(|i| !in_wires.contains(&i) && on_segment(p, s.wires[i].a, s.wires[i].b));
        // the labels: the chosen ones, and those only what moves touches
        let mut in_labels: HashSet<usize> = labels.iter().copied().filter(|&i| i < self.labels.len()).collect();
        for (i, l) in self.labels.iter().enumerate() {
            if on_moving(self, l.pos, &in_wires) && !on_kept_geom(self, l.pos) {
                in_labels.insert(i);
            }
        }
        let kept_label_at = |s: &Schematic, p: Pt| s.labels.iter().enumerate().any(|(i, l)| !in_labels.contains(&i) && l.pos == p);

        // the nets of this sheet, and where what moves meets what stays (the cut points), in a steady order
        let (net_at, names) = point_nets(&Schematic { sheets: vec![], active_sheet: 0, ..self.clone() });
        let mut cuts: Vec<Pt> = net_at.keys().copied().filter(|&p| on_moving(self, p, &in_wires) && (on_kept_geom(self, p) || kept_label_at(self, p))).collect();
        cuts.sort_unstable();
        // the power nets: those of the power symbols, and GND, which a label alone also makes the 0 V of the whole circuit
        let power_names: HashSet<String> = self.all_parts().filter(|c| c.kind.is_power_symbol()).map(power_name).chain(["GND".to_string()]).collect();
        // label names used outside what moves: other sheets, and the labels that stay
        let mut outside_names: HashSet<String> = self.labels.iter().enumerate().filter(|(i, _)| !in_labels.contains(i)).map(|(_, l)| l.text.clone()).collect();
        for (k, s) in self.sheets.iter().enumerate() {
            if k != self.active_sheet {
                outside_names.extend(s.labels.iter().map(|l| l.text.clone()));
            }
        }
        let moving_label_names: HashSet<&str> = in_labels.iter().map(|&i| self.labels[i].text.as_str()).collect();
        // the nets that leave, in the order of their first cut point (then those that leave by a label name alone)
        let mut leaving: Vec<usize> = vec![];
        for p in &cuts {
            let n = net_at[p];
            if !leaving.contains(&n) {
                leaving.push(n);
            }
        }
        let mut by_name: Vec<(String, usize)> = names.iter().flat_map(|(&n, v)| v.iter().map(move |t| (t.clone(), n))).collect();
        by_name.sort();
        for (t, n) in &by_name {
            if moving_label_names.contains(t.as_str()) && outside_names.contains(t) && !leaving.contains(n) {
                leaving.push(*n);
            }
        }

        // the box of what moves: the symbol goes in its middle, and a net leaving on the right is an output
        let mut bx = (i32::MAX, i32::MIN, i32::MAX, i32::MIN);
        for p in comps.iter().map(|&i| self.components[i].pos).chain(pins_moving.iter().copied()) {
            bx = (bx.0.min(p.0), bx.1.max(p.0), bx.2.min(p.1), bx.3.max(p.1));
        }
        let mid = ((bx.0 + bx.1) / 2, (bx.2 + bx.3) / 2);

        let used_names: HashSet<String> = self.labels.iter().chain(self.sheets.iter().flat_map(|s| s.labels.iter())).map(|l| l.text.clone()).collect();
        let mut ports: Vec<SheetPort> = vec![];
        let mut child_labels: Vec<Label> = vec![];
        let mut child_power: Vec<(Kind, String, Pt)> = vec![];
        let mut parent_labels: Vec<Label> = vec![];
        let mut parent_power: Vec<(Kind, String, Pt)> = vec![];
        let mut auto = 0;
        for &n in &leaving {
            let here: Vec<Pt> = cuts.iter().copied().filter(|p| net_at[p] == n).collect();
            let net_names: Vec<String> = names.get(&n).cloned().unwrap_or_default();
            if let Some(pw) = net_names.iter().find(|t| power_names.contains(*t)) {
                // a power net: its symbols carry it into the new sheet
                let (kind, value) = if pw == "GND" { (Kind::Ground, String::new()) } else { (Kind::Power, pw.clone()) };
                for p in here {
                    child_power.push((kind, value.clone(), p));
                    // and on the sheet that stays, when the symbol that named the net there moves away
                    let kept_symbol = (0..self.components.len()).any(|i| !in_comps.contains(&i) && self.components[i].kind.is_power_symbol() && self.components[i].pins()[0].1 == p);
                    if !kept_symbol {
                        parent_power.push((kind, value.clone(), p));
                    }
                }
                continue;
            }
            let name = net_names.iter().find(|t| !t.starts_with(crate::hierarchy::GENERATED) && !crate::bus::is_bus_label(t) && !ports.iter().any(|q| &q.name == *t)).cloned().unwrap_or_else(|| loop {
                auto += 1;
                let t = format!("P{auto}");
                if !used_names.contains(&t) && !ports.iter().any(|q| q.name == t) {
                    break t;
                }
            });
            // where the port sits: the first cut point, else a moving label or pin on the net
            let at = here.first().copied().or_else(|| in_labels.iter().map(|&i| self.labels[i].pos).filter(|p| net_at.get(p) == Some(&n)).min()).or_else(|| pins_moving.iter().copied().filter(|p| net_at.get(p) == Some(&n)).min());
            let Some(at) = at else { continue };
            let dir = if at.0 > mid.0 { PortDir::Out } else { PortDir::In };
            ports.push(SheetPort { pos: at, name: name.clone(), dir });
            for &p in here.iter().skip(1) {
                child_labels.push(Label { pos: p, text: name.clone() });
            }
            for &p in &here {
                if !self.labels.iter().enumerate().any(|(i, l)| !in_labels.contains(&i) && l.pos == p && l.text == name) {
                    parent_labels.push(Label { pos: p, text: name.clone() });
                }
            }
        }

        // take what moves off this sheet
        let moved_comps: Vec<Component> = comps.iter().map(|&i| self.components[i].clone()).collect();
        let moved_wires: Vec<Wire> = in_wires.iter().copied().collect::<std::collections::BTreeSet<_>>().into_iter().map(|i| self.wires[i].clone()).collect();
        let moved_labels: Vec<Label> = in_labels.iter().copied().collect::<std::collections::BTreeSet<_>>().into_iter().map(|i| self.labels[i].clone()).collect();
        let keep = |set: &HashSet<usize>, n: usize| (0..n).filter(|i| !set.contains(i)).collect::<Vec<_>>();
        self.components = keep(&in_comps, self.components.len()).into_iter().map(|i| self.components[i].clone()).collect();
        self.wires = keep(&in_wires, self.wires.len()).into_iter().map(|i| self.wires[i].clone()).collect();
        self.labels = keep(&in_labels, self.labels.len()).into_iter().map(|i| self.labels[i].clone()).collect();
        self.labels.extend(parent_labels);
        for (kind, value, p) in parent_power {
            let i = self.add(kind, p, 0);
            if kind == Kind::Power {
                self.components[i].value = value;
            }
        }
        let moved_refdes: Vec<String> = moved_comps.iter().filter(|c| !c.kind.is_power_symbol()).map(|c| c.refdes.clone()).collect();

        // the new sheet
        let parent = if self.sheets.is_empty() { 0 } else { self.active_sheet };
        let k = self.add_sheet();
        self.components = moved_comps;
        self.wires = moved_wires;
        // a label named like a power net would be a net of each copy in a child sheet: a power symbol of that name instead
        let (power_labels, moved_labels): (Vec<Label>, Vec<Label>) = moved_labels.into_iter().partition(|l| power_names.contains(&l.text));
        for l in power_labels {
            child_power.push(if l.text == "GND" { (Kind::Ground, String::new(), l.pos) } else { (Kind::Power, l.text, l.pos) });
        }
        self.labels = moved_labels;
        self.labels.extend(child_labels);
        child_power.sort_by_key(|x| x.2);
        child_power.dedup_by_key(|x| x.2);
        for (kind, value, p) in child_power {
            let i = self.add(kind, p, 0);
            if kind == Kind::Power {
                self.components[i].value = value;
            }
        }
        let port_names: Vec<String> = ports.iter().map(|p| p.name.clone()).collect();
        self.ports = ports;
        self.switch_sheet(parent);

        // its symbol where the parts were, a label of the port's name on each pin
        let sym = self.add_sheet_symbol(k, mid).ok_or("シートの記号を置けませんでした")?;
        self.place_free(sym, mid);
        for (pin, at) in self.components[sym].pins() {
            self.labels.push(Label { pos: at, text: pin });
        }

        // the same nets as before?
        let inst = self.components[sym].refdes.clone();
        let rename: HashMap<String, String> = moved_refdes.iter().map(|r| (r.clone(), crate::hierarchy::flat_refdes(r, std::slice::from_ref(&inst)))).collect();
        let after = pin_partition(self);
        let before = before_nets.into_iter().map(|g| { let mut g: Vec<(String, String)> = g.into_iter().map(|(r, p)| (rename.get(&r).cloned().unwrap_or(r), p)).collect(); g.sort(); g }).collect::<std::collections::BTreeSet<_>>();
        if before != after {
            return Err("子シートにすると、つながりが変わってしまうので、やめました (バスや、名前の重なるラベルがあると起きます)".into());
        }
        Ok(ChildSheet { sheet: k, symbol: sym, ports: port_names })
    }
}

impl Schematic {
    /// Moves part `i` to the nearest place around `near` where its box overlaps no other part and none of its pins touches anything
    /// (a pin, a wire, a label): what is joined to its pins is joined by the labels put there, not by chance.
    fn place_free(&mut self, i: usize, near: Pt) {
        use crate::symbol_shapes::{boxes_overlap, comp_extents, sheet_box};
        let free = |s: &Schematic, at: Pt| {
            let mut c = s.components[i].clone();
            c.pos = at;
            let b = sheet_box(c.kind, comp_extents(&c), c.pos, c.rot);
            let others = s.components.iter().enumerate().filter(|(j, _)| *j != i);
            if let Some(b) = b
                && others.clone().any(|(_, o)| sheet_box(o.kind, comp_extents(o), o.pos, o.rot).is_some_and(|ob| boxes_overlap(b, ob)))
            {
                return false;
            }
            let theirs: HashSet<Pt> = others.flat_map(|(_, o)| o.pins().into_iter().map(|p| p.1)).chain(s.labels.iter().map(|l| l.pos)).collect();
            c.pins().iter().all(|(_, p)| !theirs.contains(p) && !s.wires.iter().any(|w| on_segment(*p, w.a, w.b)))
        };
        for r in 0..60i32 {
            for dx in -r..=r {
                for dy in -r..=r {
                    if dx.abs().max(dy.abs()) == r && free(self, (near.0 + dx, near.1 + dy)) {
                        self.components[i].pos = (near.0 + dx, near.1 + dy);
                        return;
                    }
                }
            }
        }
    }
}

fn power_name(c: &Component) -> String {
    if c.kind == Kind::Ground { "GND".to_string() } else { c.value.clone() }
}

/// The pins of the flat sheet grouped by net (each group sorted), the power symbols left out.
fn pin_partition(s: &Schematic) -> std::collections::BTreeSet<Vec<(String, String)>> {
    let mut by: BTreeMap<String, Vec<(String, String)>> = BTreeMap::new();
    for n in crate::netlist::extract(s) {
        by.entry(n.name).or_default().extend(n.pins.into_iter().map(|p| (p.refdes, p.pin)));
    }
    by.into_values().map(|mut v| { v.sort(); v }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// V1 drives R1 and C1 in series to ground, with R2 as the load: R1 and C1 are made a child sheet. The net between R1 and V1 and the
    /// output to R2 become ports, the ground goes in as a symbol, and every pin is on the same net as before.
    fn rc() -> Schematic {
        let mut s = Schematic::default();
        let v = s.add(Kind::VSource, (0, 0), 0);
        let r = s.add(Kind::Resistor, (10, -10), 0);
        let c = s.add(Kind::Capacitor, (20, 0), 1);
        let r2 = s.add(Kind::Resistor, (30, -10), 0);
        let g = s.add(Kind::Ground, (0, 10), 0);
        let pin = |s: &Schematic, i: usize, k: usize| s.components[i].pins()[k].1;
        let (v0, v1) = (pin(&s, v, 0), pin(&s, v, 1));
        let (r0, r1) = (pin(&s, r, 0), pin(&s, r, 1));
        let (c0, c1) = (pin(&s, c, 0), pin(&s, c, 1));
        let (q0, q1) = (pin(&s, r2, 0), pin(&s, r2, 1));
        let gp = pin(&s, g, 0);
        for (a, b) in [(v0, (v0.0, r0.1)), ((v0.0, r0.1), r0), (r1, (c0.0, r1.1)), ((c0.0, r1.1), c0), ((c0.0, r1.1), q0), (v1, gp), (c1, (c1.0, gp.1)), ((c1.0, gp.1), gp), (q1, (q1.0, gp.1)), ((q1.0, gp.1), (c1.0, gp.1))] {
            if a != b {
                s.wires.push(Wire { a, b });
            }
        }
        s
    }

    #[test]
    fn parts_go_to_a_child_sheet_with_the_same_nets() {
        let mut s = rc();
        let nets = netlist::extract(&s).len();
        let (r, c) = (1, 2);
        let out = s.make_child_sheet(&[r, c], &[], &[]).unwrap();
        assert_eq!(s.sheet_count(), 2);
        assert_eq!(out.ports.len(), 2, "{:?}", out.ports);
        // the parts left the sheet, the symbol took their place
        assert!(s.components.iter().all(|c| c.refdes != "R1" && c.refdes != "C1"));
        assert!(s.components[out.symbol].sub.is_some());
        let flat = s.flat();
        assert!(flat.components.iter().any(|c| c.refdes == "R1_CH1"));
        assert_eq!(netlist::extract(&s).len(), nets);
        assert!(netlist::erc(&s).iter().all(|p| p.severity != netlist::Severity::Error), "{:?}", netlist::erc(&s).iter().map(|p| &p.message).collect::<Vec<_>>());
    }

    #[test]
    fn a_net_named_by_a_label_keeps_its_name_as_the_port() {
        let mut s = rc();
        let out_pt = s.components[3].pins()[0].1;
        s.labels.push(Label { pos: out_pt, text: "OUT".into() });
        let out = s.make_child_sheet(&[1, 2], &[], &[]).unwrap();
        assert!(out.ports.contains(&"OUT".to_string()), "{:?}", out.ports);
    }

    #[test]
    fn what_cannot_be_moved_is_refused_and_nothing_changes() {
        let mut s = rc();
        let was = s.clone();
        assert!(s.make_child_sheet(&[4], &[], &[]).is_err(), "a ground symbol alone");
        assert!(s.make_child_sheet(&[], &[], &[]).is_err());
        assert_eq!(s, was);
        // a sheet symbol, and the parts of a child sheet
        let out = s.make_child_sheet(&[1, 2], &[], &[]).unwrap();
        assert!(s.make_child_sheet(&[out.symbol], &[], &[]).is_err());
        s.switch_sheet(out.sheet);
        assert!(s.make_child_sheet(&[0], &[], &[]).is_err());
    }

    /// Every sample: its parts in the left half made a child sheet keep every pin on its net and ERC finds no new mistake (a refusal
    /// would leave the sheet as it was; none is refused now).
    #[test]
    fn every_sample_keeps_its_nets_or_is_left_alone() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
        let (mut made, mut refused) = (0, 0);
        for f in std::fs::read_dir(&dir).unwrap() {
            let p = f.unwrap().path();
            if p.extension().is_none_or(|e| e != "schjson") {
                continue;
            }
            let Ok(mut s) = serde_json::from_str::<Schematic>(&std::fs::read_to_string(&p).unwrap()) else { continue };
            if !s.sheets.is_empty() {
                continue;
            }
            let xs: Vec<i32> = s.components.iter().map(|c| c.pos.0).collect();
            let Some(mid) = xs.iter().copied().min().zip(xs.iter().copied().max()).map(|(a, b)| (a + b) / 2) else { continue };
            let pick: Vec<usize> = (0..s.components.len()).filter(|&i| s.components[i].pos.0 < mid && s.components[i].sub.is_none()).collect();
            let was = s.clone();
            let errors = |s: &Schematic| netlist::erc(s).into_iter().filter(|p| p.severity == netlist::Severity::Error).map(|p| p.message).collect::<Vec<_>>();
            let errs = errors(&s);
            match s.make_child_sheet(&pick, &[], &[]) {
                Ok(_) => {
                    let now = errors(&s);
                    assert!(now.len() <= errs.len(), "{}: ERC {errs:?} -> {now:?}", p.display());
                    made += 1;
                }
                Err(e) => {
                    eprintln!("{}: {e}", p.display());
                    assert_eq!(s, was, "{}", p.display());
                    refused += 1;
                }
            }
        }
        assert!(made > 150 && refused == 0, "{made} made, {refused} refused");
    }
}
