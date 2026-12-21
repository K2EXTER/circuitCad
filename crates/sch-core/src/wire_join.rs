//! Keeping the wires tidy as they are drawn: a new wire's straight runs are joined with the wires lying along the same row or
//! column (overlapping wires become one, so no wire hides under another), and every wire is cut where something connects to it
//! partway (the end of another wire, a pin, a label, a port), so each piece between joints can be picked and deleted on its own.
//! The nets stay the same: a point lying on a wire already joins it (`netlist::connectivity`), and the pieces cover the same
//! points as before.

use crate::{on_segment, Pt, Schematic, Wire};
use std::collections::BTreeSet;

/// A row (`y`) or a column (`x`) of the grid.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Line {
    Row(i32),
    Col(i32),
}

fn line_of(w: &Wire) -> Option<Line> {
    if w.a == w.b {
        None
    } else if w.a.1 == w.b.1 {
        Some(Line::Row(w.a.1))
    } else if w.a.0 == w.b.0 {
        Some(Line::Col(w.a.0))
    } else {
        None
    }
}

/// The span of a wire along its line.
fn span(w: &Wire, l: Line) -> (i32, i32) {
    match l {
        Line::Row(_) => (w.a.0.min(w.b.0), w.a.0.max(w.b.0)),
        Line::Col(_) => (w.a.1.min(w.b.1), w.a.1.max(w.b.1)),
    }
}

fn wire_on(l: Line, lo: i32, hi: i32) -> Wire {
    match l {
        Line::Row(y) => Wire { a: (lo, y), b: (hi, y) },
        Line::Col(x) => Wire { a: (x, lo), b: (x, hi) },
    }
}

impl Schematic {
    /// Tidies the wires around the new wires `new` (already in `self.wires`): along each row and column they run on, wires that
    /// overlap or meet end to end become one wire; then every wire is cut at the points where something joins it partway. A
    /// slanted new wire only loses its exact copies. Returns whether anything changed.
    pub fn join_wires(&mut self, new: &[Wire]) -> bool {
        let before = self.wires.clone();
        let lines: BTreeSet<Line> = new.iter().filter_map(line_of).collect();
        // 1. along each line: the union of the wires on it, as separate runs
        let (on, mut rest): (Vec<Wire>, Vec<Wire>) = std::mem::take(&mut self.wires).into_iter().partition(|w| line_of(w).is_some_and(|l| lines.contains(&l)));
        for &l in &lines {
            let mut spans: Vec<(i32, i32)> = on.iter().filter(|w| line_of(w) == Some(l)).map(|w| span(w, l)).collect();
            spans.sort_unstable();
            let mut runs: Vec<(i32, i32)> = vec![];
            for (lo, hi) in spans {
                match runs.last_mut() {
                    Some(r) if lo <= r.1 => r.1 = r.1.max(hi),
                    _ => runs.push((lo, hi)),
                }
            }
            rest.extend(runs.into_iter().map(|(lo, hi)| wire_on(l, lo, hi)));
        }
        // a slanted wire drawn over an equal one: keep one
        let mut seen: Vec<(Pt, Pt)> = vec![];
        rest.retain(|w| {
            if line_of(w).is_some() {
                return true;
            }
            let key = if w.a <= w.b { (w.a, w.b) } else { (w.b, w.a) };
            let dup = seen.contains(&key);
            seen.push(key);
            !dup
        });
        rest.retain(|w| w.a != w.b);
        self.wires = rest;
        // 2. the joints: ends of wires, pins, labels, ports
        let mut joints: BTreeSet<Pt> = self.wires.iter().flat_map(|w| [w.a, w.b]).collect();
        joints.extend(self.components.iter().flat_map(|c| c.pins().into_iter().map(|p| p.1)));
        joints.extend(self.labels.iter().map(|l| l.pos));
        joints.extend(self.ports.iter().map(|p| p.pos));
        let mut out = Vec::with_capacity(self.wires.len());
        for w in std::mem::take(&mut self.wires) {
            // only wires on the new wires' lines, or with a new wire's end on them, can have gained a joint
            let touched = line_of(&w).is_some_and(|l| lines.contains(&l)) || new.iter().any(|n| [n.a, n.b].iter().any(|&p| p != w.a && p != w.b && on_segment(p, w.a, w.b)));
            if !touched {
                out.push(w);
                continue;
            }
            let mut cuts: Vec<Pt> = joints.iter().copied().filter(|&p| p != w.a && p != w.b && on_segment(p, w.a, w.b)).collect();
            let d = |p: Pt| (p.0 - w.a.0).abs() + (p.1 - w.a.1).abs();
            cuts.sort_by_key(|&p| d(p));
            let mut from = w.a;
            for p in cuts {
                out.push(Wire { a: from, b: p });
                from = p;
            }
            out.push(Wire { a: from, b: w.b });
        }
        self.wires = out;
        let same = before.len() == self.wires.len() && before.iter().all(|w| self.wires.iter().any(|x| (x.a == w.a && x.b == w.b) || (x.a == w.b && x.b == w.a)));
        if same {
            // nothing changed: keep the wires as they were (their order and their direction)
            self.wires = before;
        }
        !same
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Kind;

    fn has(s: &Schematic, a: Pt, b: Pt) -> bool {
        s.wires.iter().any(|w| (w.a == a && w.b == b) || (w.a == b && w.b == a))
    }

    /// A wire ending partway along another cuts it there (a T: three wires meet at the joint), and a wire crossing without
    /// ending on it does not.
    #[test]
    fn a_wire_ending_on_another_cuts_it_there() {
        let mut s = Schematic::default();
        s.wires.push(Wire { a: (0, 0), b: (10, 0) });
        s.wires.push(Wire { a: (20, -5), b: (20, 5) });
        let new = Wire { a: (4, 0), b: (4, 6) };
        s.wires.push(new.clone());
        assert!(s.join_wires(&[new]));
        assert_eq!(s.wires.len(), 4);
        assert!(has(&s, (0, 0), (4, 0)) && has(&s, (4, 0), (10, 0)) && has(&s, (4, 0), (4, 6)));
        // a wire across the other's middle, ending past it, cuts nothing
        let cross = Wire { a: (15, 0), b: (25, 0) };
        s.wires.push(cross.clone());
        s.join_wires(&[cross]);
        assert!(has(&s, (20, -5), (20, 5)) && has(&s, (15, 0), (25, 0)));
    }

    /// A wire drawn over another along the same line leaves one wire over their union; one drawn over a part of another is
    /// gone; wires meeting end to end with nothing else there become one, and a joint in between keeps them apart.
    #[test]
    fn overlapping_wires_become_one() {
        let mut s = Schematic::default();
        s.wires.push(Wire { a: (0, 0), b: (10, 0) });
        let new = Wire { a: (6, 0), b: (14, 0) };
        s.wires.push(new.clone());
        assert!(s.join_wires(&[new]));
        assert_eq!(s.wires.len(), 1);
        assert!(has(&s, (0, 0), (14, 0)));
        let inside = Wire { a: (12, 0), b: (3, 0) };
        s.wires.push(inside.clone());
        s.join_wires(&[inside]);
        assert_eq!(s.wires.len(), 1, "the wire drawn over a part of the other is gone");
        // a part's pins at (14, 0) and (18, 0) and a wire continuing from the end through the part: the pins are joints, so the
        // wires stay apart there
        let r = s.add(Kind::Resistor, (16, 0), 0);
        assert_eq!(s.components[r].pins().iter().map(|p| p.1).collect::<Vec<_>>(), [(14, 0), (18, 0)]);
        let on = Wire { a: (14, 0), b: (20, 0) };
        s.wires.push(on.clone());
        s.join_wires(&[on]);
        assert_eq!(s.wires.len(), 3);
        assert!(has(&s, (0, 0), (14, 0)) && has(&s, (14, 0), (18, 0)) && has(&s, (18, 0), (20, 0)));
    }

    /// The nets of every sample stay the same when each of its wires is joined again as if just drawn.
    #[test]
    fn joining_keeps_the_nets_of_every_sample() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
        let mut n = 0;
        for e in std::fs::read_dir(dir).unwrap().flatten() {
            let p = e.path();
            if p.extension().is_none_or(|x| x != "schjson") {
                continue;
            }
            let Ok(s) = serde_json::from_str::<Schematic>(&std::fs::read_to_string(&p).unwrap()) else { continue };
            let nets = |s: &Schematic| {
                let mut v: Vec<Vec<String>> = crate::netlist::extract(s).into_iter().map(|n| n.pins.iter().map(|r| format!("{}.{}", r.refdes, r.pin)).collect()).collect();
                v.iter_mut().for_each(|x| x.sort());
                v.sort();
                v
            };
            let want = nets(&s);
            let mut t = s.clone();
            for w in s.wires.clone() {
                t.join_wires(&[w]);
            }
            assert_eq!(nets(&t), want, "{}", p.display());
            n += 1;
        }
        assert!(n > 100, "{n} samples");
    }
}
