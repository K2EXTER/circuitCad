//! Things a board may get away with, seen from its shapes alone, each with why it matters and what to do: what makes noise (`emc.rs`,
//! 候補 AA12) and where parts and joints crack (`cracks.rs`, 候補 AA9). None of them is a rule of the fab: the board works on the bench
//! with all of them, and the trouble comes later, in the field or at an EMC test. So they are not among the DRC's findings but in a
//! window of their own.

mod cracks;
mod emc;

use crate::model::{Board, Part, Point};
use crate::zonefill::FillShape;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Topic {
    Emc,
    Crack,
}

impl Topic {
    pub fn label(self) -> &'static str {
        match self {
            Topic::Emc => "ノイズ (EMC)",
            Topic::Crack => "割れとはんだのひび",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Topic::Emc => "emc",
            Topic::Crack => "crack",
        }
    }
}

/// A kind of finding in a few words, the heading over its findings.
pub fn kind_title(kind: &str) -> &'static str {
    match kind {
        "via_return" => "層を変える所に GND のビアが無い",
        "slit" => "ベタの切れ目をまたぐ配線",
        "plane_edge" => "ベタの端を走る配線",
        "protection" => "コネクタの保護が遠い",
        "crystal" => "水晶の下を通る配線",
        "switching_area" => "スイッチングの銅が広い",
        "large_chip" => "大きいチップ部品",
        "near_screw" => "ネジ穴のそばのコンデンサ",
        "edge_across" | "edge_near" => "基板の端のコンデンサ",
        "near_plug" => "コネクタのそばのコンデンサ",
        "heavy" => "重い部品",
        _ => "",
    }
}

/// One finding.
#[derive(Clone, Debug, PartialEq)]
pub struct Advice {
    pub topic: Topic,
    /// The check it comes from ("via_return"), for the command line and the tests.
    pub kind: &'static str,
    /// What is where, with the numbers.
    pub what: String,
    /// Why it matters, and what to do: the same for every finding of the kind.
    pub why: &'static str,
    pub fix: &'static str,
    pub at: Point,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AdviceSettings {
    /// The board is broken out of its panel along V grooves (or by hand): it bends at the edges.
    pub v_cut: bool,
}

impl Default for AdviceSettings {
    fn default() -> Self {
        Self { v_cut: true }
    }
}

/// Every check, the noise first.
pub fn check(board: &Board, s: &AdviceSettings) -> Vec<Advice> {
    if board.outline.len() < 3 {
        return vec![];
    }
    let mut out = emc::check(board);
    out.extend(cracks::check(board, s));
    out
}

/// Whether copper of `shapes` lies at `p`.
fn covered(shapes: &[FillShape], p: Point) -> bool {
    use crate::geom::inside_polygon;
    shapes.iter().any(|s| inside_polygon(&s.outer, p) && !s.holes.iter().any(|h| inside_polygon(h, p)))
}

/// A connector, by its designator.
fn is_connector(refdes: &str) -> bool {
    let letters: String = refdes.chars().take_while(|c| c.is_ascii_alphabetic()).collect();
    matches!(letters.to_ascii_uppercase().as_str(), "J" | "P" | "CN" | "CON" | "USB" | "X" | "TB")
}

/// How far the nearest pads of two parts are apart (mm, centre to centre), with where; on the nets both have when `shared`.
fn between(board: &Board, a: &str, b: &str, shared: Option<&str>) -> Option<(f64, Point)> {
    let pads = |r: &str| board.pads.iter().filter(move |p| p.refdes == r).filter(|p| shared.is_none_or(|n| p.net == n)).map(|p| p.pos).collect::<Vec<_>>();
    let (pa, pb) = (pads(a), pads(b));
    pa.iter().flat_map(|x| pb.iter().map(move |y| (x.dist(*y), *y))).min_by(|x, y| x.0.total_cmp(&y.0))
}

fn centre_of(board: &Board, part: &Part) -> Point {
    crate::autoplace::extent(board, &part.refdes).map_or(part.pos, |(lo, hi)| Point::new((lo.x + hi.x) / 2.0, (lo.y + hi.y) / 2.0))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Hole, Pad, PadShape, Side, Track, Via, Zone};

    fn pt(x: f64, y: f64) -> Point {
        Point::new(x, y)
    }

    /// A part with its pads at `at` (net each), through the board when `drill`.
    fn part(b: &mut Board, refdes: &str, footprint: &str, pads: &[(f64, f64, &str)], drill: bool) {
        for (k, (x, y, net)) in pads.iter().enumerate() {
            let mut p = Pad::new(pt(*x, *y), PadShape::Circle { d: 1.0 }, drill.then_some(0.6), Side::Top);
            (p.refdes, p.pin, p.net) = (refdes.into(), (k + 1).to_string(), net.to_string());
            b.pads.push(p);
        }
        b.parts.push(Part { refdes: refdes.into(), value: String::new(), footprint: footprint.into(), pos: pt(pads[0].0, pads[0].1), rot: 0, side: Side::Top });
    }

    fn track(b: &mut Board, side: Side, points: &[(f64, f64)]) {
        b.tracks.extend(points.windows(2).map(|w| Track { side, a: pt(w[0].0, w[0].1), b: pt(w[1].0, w[1].1), width: 0.3 }));
    }

    fn pour(b: &mut Board, side: Side) {
        let o = [pt(0.5, 0.5), pt(59.5, 0.5), pt(59.5, 39.5), pt(0.5, 39.5)];
        b.zones.push(Zone::new("GND", side, o.to_vec()));
    }

    fn kinds(b: &Board) -> Vec<&'static str> {
        check(b, &AdviceSettings::default()).iter().map(|a| a.kind).collect()
    }

    #[test]
    fn a_clock_that_changes_layers_wants_a_ground_via_beside_it() {
        let mut b = Board::new("t", 60.0, 40.0);
        part(&mut b, "R1", "R_0805", &[(10.0, 20.0, "CLK"), (8.0, 20.0, "X")], false);
        part(&mut b, "J1", "H", &[(50.0, 20.0, "CLK"), (50.0, 30.0, "GND")], true);
        track(&mut b, Side::Top, &[(10.0, 20.0), (30.0, 20.0)]);
        track(&mut b, Side::Bottom, &[(30.0, 20.0), (50.0, 20.0)]);
        b.vias.push(Via { pos: pt(30.0, 20.0), diameter: 0.6, drill: 0.3, net: "CLK".into() });
        pour(&mut b, Side::Bottom);
        // one layer of ground: there is nothing to join
        assert!(!kinds(&b).contains(&"via_return"));
        pour(&mut b, Side::Top);
        assert!(kinds(&b).contains(&"via_return"));
        b.vias.push(Via { pos: pt(30.0, 22.0), diameter: 0.6, drill: 0.3, net: "GND".into() });
        assert!(!kinds(&b).contains(&"via_return"));
        // a slow signal is left alone
        b.vias.pop();
        for p in b.pads.iter_mut().filter(|p| p.net == "CLK") {
            p.net = "LED".into();
        }
        b.vias[0].net = "LED".into();
        assert!(!kinds(&b).contains(&"via_return"));
    }

    #[test]
    fn a_long_cut_in_the_plane_counts_and_a_short_crossing_does_not() {
        let board = |reach: f64| {
            let mut b = Board::new("t", 60.0, 40.0);
            part(&mut b, "R1", "R_0805", &[(10.0, 20.0, "CLK"), (8.0, 20.0, "X")], false);
            part(&mut b, "R2", "R_0805", &[(50.0, 20.0, "CLK"), (52.0, 20.0, "Y")], false);
            part(&mut b, "J2", "H", &[(55.0, 35.0, "GND")], true);
            track(&mut b, Side::Top, &[(10.0, 20.0), (50.0, 20.0)]);
            part(&mut b, "J1", "H", &[(30.0, 20.0 - reach, "V5"), (30.0, 20.0 + reach, "V5")], true);
            track(&mut b, Side::Bottom, &[(30.0, 20.0 - reach), (30.0, 20.0 + reach)]);
            pour(&mut b, Side::Bottom);
            b
        };
        assert!(kinds(&board(12.0)).contains(&"slit"));
        assert!(!kinds(&board(3.0)).contains(&"slit"));
    }

    #[test]
    fn a_ceramic_across_the_edge_or_by_a_screw_and_a_protection_behind_the_ic() {
        let mut b = Board::new("t", 60.0, 40.0);
        part(&mut b, "C1", "C_1206", &[(55.0, 20.0, "V5"), (58.0, 20.0, "GND")], false);
        // the same, along the edge: fine at this distance
        part(&mut b, "C2", "C_1206", &[(56.0, 28.0, "V5"), (56.0, 31.0, "GND")], false);
        part(&mut b, "C3", "CP_Radial_D5_P2.0", &[(57.0, 10.0, "V5"), (59.0, 10.0, "GND")], true);
        let found = check(&b, &AdviceSettings::default());
        assert_eq!(found.iter().filter(|a| a.kind == "edge_across").map(|a| a.what.contains("C1")).collect::<Vec<_>>(), [true], "{found:?}");
        assert!(!found.iter().any(|a| a.what.contains("C2") || a.what.contains("C3")), "{found:?}");
        b.holes.push(Hole::new(pt(52.0, 28.0), 3.2));
        assert!(kinds(&b).contains(&"near_screw"));
        // connector, IC, protection in this order on the line
        part(&mut b, "J1", "H", &[(5.0, 10.0, "DATA")], true);
        part(&mut b, "U1", "S", &[(15.0, 10.0, "DATA")], false);
        part(&mut b, "D1", "PESD5V0", &[(25.0, 10.0, "DATA"), (26.0, 10.0, "GND")], false);
        assert!(kinds(&b).contains(&"protection"));
        for p in b.pads.iter_mut().filter(|p| p.refdes == "D1") {
            p.pos.x -= 17.0;
        }
        assert!(!kinds(&b).contains(&"protection"));
    }
}
