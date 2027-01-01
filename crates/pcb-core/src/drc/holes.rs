//! How near two holes are to each other, wall to wall. Between two drilled holes only board material stands: when it gets thin the drill
//! wanders into the first hole or breaks, and the strip between them cracks out. Copper clearance says nothing about it (two vias of one
//! net may touch), and it is the same for holes of one net. Fabs give two numbers: a small one between vias, and a larger one as soon as
//! one of the two is a component's hole or a screw hole (`Rules::via_hole_gap`, `Rules::pad_hole_gap`).

use super::*;

/// A hole of the board: the segment its centre runs along (a slot; a point for a round hole), its radius, and whose it is.
#[derive(Clone, Copy, Debug)]
struct Drilled {
    a: Point,
    b: Point,
    r: f64,
    via: bool,
}

impl Drilled {
    fn via(v: &Via) -> Self {
        Self { a: v.pos, b: v.pos, r: v.drill / 2.0, via: true }
    }

    fn reach(&self) -> (f64, f64) {
        (self.a.x.min(self.b.x) - self.r, self.a.x.max(self.b.x) + self.r)
    }

    /// The board left between the two (negative: they cut into each other).
    fn wall(&self, o: &Drilled) -> f64 {
        seg_seg(self.a, self.b, o.a, o.b) - self.r - o.r
    }
}

/// Every hole: the vias first, in their order.
fn holes(board: &Board) -> Vec<Drilled> {
    let mut out: Vec<Drilled> = board.vias.iter().map(Drilled::via).collect();
    out.extend(board.pads.iter().filter_map(|p| {
        let d = p.drill?;
        let (a, b) = slot_ends(p.pos, d, p.slot, p.slot_v);
        Some(Drilled { a, b, r: d / 2.0, via: false })
    }));
    out.extend(board.holes.iter().map(|h| {
        let (a, b) = h.ends();
        Drilled { a, b, r: h.drill / 2.0, via: false }
    }));
    out
}

/// Every hole as the segment its centre runs along, its radius, and whether it is a via's (for the router).
pub(crate) fn hole_shapes(board: &Board) -> Vec<(Point, Point, f64, bool)> {
    holes(board).into_iter().map(|h| (h.a, h.b, h.r, h.via)).collect()
}

fn need(r: &Rules, x: &Drilled, y: &Drilled) -> f64 {
    if x.via && y.via { r.via_hole_gap } else { r.pad_hole_gap }
}

/// Pairs of holes with less board between them than the fab asks for.
pub fn hole_gap_checks(board: &Board) -> Vec<Violation> {
    let mut all = holes(board);
    all.sort_by(|x, y| x.reach().0.total_cmp(&y.reach().0));
    let widest = board.rules.via_hole_gap.max(board.rules.pad_hole_gap);
    let mut out = vec![];
    for (i, x) in all.iter().enumerate() {
        let end = x.reach().1 + widest;
        for y in all[i + 1..].iter().take_while(|y| y.reach().0 <= end) {
            let (wall, least) = (x.wall(y), need(&board.rules, x, y));
            if wall + 1e-9 >= least {
                continue;
            }
            let at = gap_point(&Geo::Cap { a: x.a, b: x.b, r: x.r }, &Geo::Cap { a: y.a, b: y.b, r: y.r });
            let what = if x.via && y.via { "ビアの穴どうし" } else { "穴どうし" };
            out.push(v(
                if wall < 1e-9 {
                    format!("{what}が重なっています。2 つ目の穴をあけるときにドリルが逃げて、折れたり、穴の中の銅がはがれたりします。片方を消すか、{least:.2}mm 以上離しましょう")
                } else {
                    format!("{what}の間に残る板が {wall:.3}mm で、最小 {least:.2}mm より薄いです。薄いと、穴をあけるときに割れたり、ドリルがずれたりします。同じネットでも離しましょう")
                },
                at,
            ));
        }
    }
    out
}

/// How many findings of [`hole_gap_checks`] the vias `changed` have a part in (a pair of two of them counts once).
pub(super) fn via_hole_findings(board: &Board, changed: &[usize]) -> usize {
    if changed.is_empty() {
        return 0;
    }
    let all = holes(board);
    changed
        .iter()
        .map(|&k| {
            let x = all[k];
            all.iter().enumerate().filter(|(j, y)| *j != k && !(*j < k && changed.contains(j)) && x.wall(y) + 1e-9 < need(&board.rules, &x, y)).count()
        })
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn board(pads: &[(f64, f64)], vias: &[(f64, f64)]) -> Board {
        let mut b = Board::new("t", 30.0, 20.0);
        for &(x, d) in pads {
            b.pads.push(Pad { net: "A".into(), ..Pad::new(Point::new(x, 10.0), PadShape::Circle { d: d + 0.6 }, Some(d), Side::Top) });
        }
        for &(x, d) in vias {
            b.vias.push(Via { pos: Point::new(x, 10.0), diameter: d + 0.3, drill: d, net: "A".into() });
        }
        b
    }

    #[test]
    fn vias_may_be_nearer_than_component_holes_and_one_net_does_not_excuse_them() {
        // (the rules: 0.28 mm between vias, 0.45 mm beside a component's hole)
        for (pads, vias, found) in [
            (vec![], vec![(10.0, 0.3), (10.6, 0.3)], 0),
            (vec![], vec![(10.0, 0.3), (10.5, 0.3)], 1),
            (vec![(10.0, 1.0)], vec![(11.1, 0.3)], 0),
            (vec![(10.0, 1.0)], vec![(11.0, 0.3)], 1),
            (vec![(10.0, 1.0), (11.27, 0.8)], vec![], 1),
            (vec![(10.0, 1.0), (12.54, 1.0)], vec![], 0),
        ] {
            let b = board(&pads, &vias);
            let list = hole_gap_checks(&b);
            assert_eq!(list.len(), found, "{pads:?} {vias:?}: {list:?}");
            assert_eq!(check(&b).len(), found, "one net: the copper may touch, the holes may not");
            let all: Vec<usize> = (0..vias.len()).collect();
            if !vias.is_empty() {
                assert_eq!(via_hole_findings(&b, &all), found);
            }
        }
        let twice = hole_gap_checks(&board(&[], &[(10.0, 0.3), (10.0, 0.3)]));
        assert!(twice.len() == 1 && twice[0].message.contains("重なって"), "{twice:?}");
    }

    #[test]
    fn a_slot_and_a_screw_hole_count_with_their_walls() {
        let mut b = board(&[(10.0, 1.0)], &[]);
        b.pads[0].slot = 3.0;
        b.pads[0].shape = PadShape::Oval { w: 3.6, h: 1.6 };
        // the slot reaches to x = 11.5; the screw hole from 11.9
        b.holes.push(Hole::new(Point::new(13.5, 10.0), 3.2));
        let list = hole_gap_checks(&b);
        assert!(list.len() == 1 && (list[0].at.x - 11.7).abs() < 1e-6, "{list:?}");
        b.holes[0].pos.x += 0.1;
        assert!(hole_gap_checks(&b).is_empty());
    }
}

#[cfg(test)]
mod samples {
    use super::*;

    /// Every board in the shipped sample files.
    fn boards() -> Vec<(String, Board)> {
        fn dig(v: &serde_json::Value, name: &str, out: &mut Vec<(String, Board)>) {
            match v {
                serde_json::Value::Object(o) if o.contains_key("outline") && o.contains_key("pads") && o.contains_key("rules") => {
                    out.push((name.to_string(), serde_json::from_value(v.clone()).unwrap()));
                }
                serde_json::Value::Object(o) => o.values().for_each(|x| dig(x, name, out)),
                serde_json::Value::Array(a) => a.iter().for_each(|x| dig(x, name, out)),
                _ => {}
            }
        }
        let mut out = vec![];
        for e in std::fs::read_dir(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples")).unwrap().flatten() {
            let p = e.path();
            if p.extension().is_some_and(|x| x == "ccproj" || x == "pcbjson") {
                dig(&serde_json::from_slice(&std::fs::read(&p).unwrap()).unwrap(), &p.file_name().unwrap().to_string_lossy(), &mut out);
            }
        }
        out
    }

    #[test]
    fn only_the_sample_of_the_check_has_holes_too_near() {
        let all = boards();
        assert!(all.len() > 15, "{}", all.len());
        for (name, b) in all {
            let found = hole_gap_checks(&b);
            // (the sample of these checks has one pair of vias too near, and one pair accepted)
            let wanted = if name == "soldering_checks.ccproj" { 2 } else { 0 };
            assert_eq!(found.len(), wanted, "{name}: {found:?}");
            if wanted > 0 {
                assert_eq!(split_accepted(&b, found).0.len(), 1);
                assert_eq!((via_in_pad_checks(&b).len(), tombstone_checks(&b).len()), (1, 3));
            }
        }
    }
}
