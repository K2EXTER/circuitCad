//! Pads of any outline (`PadShape::Poly`): the outline itself, the DRC, the pours, the router, the placing and the Gerber files.

use crate::autoroute::{autoroute, RouteOptions};
use crate::drc::connectivity;
use crate::gerber_view::{parse_gerber, rasterize, Aperture, Frame, Prim};
use crate::package::{PackageSpec, PadSpec};
use crate::polypad::{anchor, PolyPad};
use crate::shape::{Shape, Vertex};
use crate::*;

fn p(x: f64, y: f64) -> Point {
    Point::new(x, y)
}

/// A U open to the right, 4 x 3 mm: a 1 mm wide spine on the left (the position is in it) and two 0.8 mm arms; the notch is
/// 1.4 mm high and 3 mm deep.
fn u_shape() -> Shape {
    Shape::from_points(&[p(-0.5, -1.5), p(3.5, -1.5), p(3.5, -0.7), p(0.5, -0.7), p(0.5, 0.7), p(3.5, 0.7), p(3.5, 1.5), p(-0.5, 1.5)])
}

fn u() -> PadShape {
    PadShape::Poly(PolyPad::new(&u_shape()).unwrap())
}

fn pad(at: Point, shape: PadShape, net: &str, r: &str) -> Pad {
    let mut q = Pad::new(at, shape, None, Side::Top);
    (q.net, q.refdes, q.pin) = (net.into(), r.into(), "1".into());
    q
}

fn board(pads: Vec<Pad>) -> Board {
    let mut b = Board::new("t", 30.0, 20.0);
    b.pads = pads;
    b
}

#[test]
fn an_outline_knows_its_area_its_box_and_its_notch() {
    let s = u();
    assert!((s.area() - (4.0 * 3.0 - 3.0 * 1.4)).abs() < 1e-9);
    assert_eq!(s.size(), (7.0, 3.0), "centred on the position");
    assert_eq!(s.bounds(), (p(-0.5, -1.5), p(3.5, 1.5)));
    assert!(s.contains(0.0, 0.0, 0.4) && !s.contains(2.0, 0.0, 0.0) && s.contains(2.0, 1.1, 0.3));
    // the same outline is the same entry: comparing is cheap, and drawn the other way round it is as good
    assert_eq!(u(), s);
    let mut back = u_shape();
    back.verts.reverse();
    assert!((PolyPad::new(&back).unwrap().area() - s.area()).abs() < 1e-9);
    // a half round end: the arc counts
    let d = Shape { verts: vec![Vertex::line(p(-1.0, -1.0)), Vertex { p: p(1.0, -1.0), arc_mid: Some(p(2.0, 0.0)) }, Vertex::line(p(1.0, 1.0)), Vertex::line(p(-1.0, 1.0))] };
    let a = PolyPad::new(&d).unwrap().area();
    assert!((a - (4.0 + std::f64::consts::PI / 2.0)).abs() < 0.02, "{a}");
}

#[test]
fn what_is_not_one_outline_round_the_position_is_refused() {
    let err = |pts: &[Point]| PolyPad::new(&Shape::from_points(pts)).unwrap_err();
    assert!(err(&[p(0.0, 0.0), p(1.0, 0.0)]).contains("3 つ以上"));
    assert!(err(&[p(-1.0, -1.0), p(1.0, 1.0), p(1.0, -1.0), p(-1.0, 1.0)]).contains("交わ"));
    assert!(err(&[p(1.0, 1.0), p(2.0, 1.0), p(2.0, 2.0)]).contains("外にあります"));
    // a side that runs back over the one before it
    assert!(err(&[p(-1.0, -1.0), p(2.0, -1.0), p(1.0, -1.0), p(1.0, 1.0), p(-1.0, 1.0)]).contains("交わ"));
    // where to put the position: in the spine of the U (its box's middle is in the notch); a plain shape's own middle
    let a = anchor(&u_shape()).unwrap();
    assert!(PolyPad::new(&u_shape().moved(p(-a.x, -a.y))).is_ok() && u_shape().flatten().iter().all(|q| q.dist(a) > 0.39), "{a:?}");
    assert_eq!(anchor(&Shape::rect(1.0, 1.0, 9.0, 2.0, 0.0)), Some(p(5.0, 1.5)));
}

#[test]
fn turned_and_seen_from_below_it_is_another_outline() {
    let s = u();
    let half = s.rotated90().rotated90();
    assert_ne!(half, s, "a half turn is not the same pad");
    assert_eq!(half.bounds(), (p(-3.5, -1.5), p(0.5, 1.5)));
    assert_eq!(half.rotated90().rotated90(), s);
    assert_eq!(s.placed(2, true).bounds(), s.bounds(), "mirrored and half turned: this U is the same upside down");
    assert_eq!(s.placed(1, false).bounds(), (p(-1.5, -0.5), p(1.5, 3.5)));
    // grown: every side out by the same amount, the notch smaller; closed when it is too narrow
    let g = s.grown(0.2);
    let (lo, hi) = g.bounds();
    assert!((lo.x + 0.7).abs() < 1e-3 && (hi.y - 1.7).abs() < 1e-3);
    assert!(g.contains(2.0, 0.51, 0.0) && !g.contains(2.0, 0.49, 0.0) && !g.contains(3.69, 1.69, 0.0), "round corners");
    assert!(s.grown(0.75).contains(2.0, 0.0, 0.0));
    assert!(s.grown(-0.1).contains(2.0, 1.1, 0.29) && !s.grown(-0.1).contains(2.0, 1.45, 0.0));
}

#[test]
fn a_placed_part_carries_its_outline_with_it() {
    let spec = PackageSpec::Explicit { pads: vec![PadSpec::from(&footprints::FpPad { pin: "1".into(), pos: p(1.0, 0.0), shape: u(), drill: None, slot: 0.0, slot_v: false })], holes: vec![] };
    // through the file and back
    let text = serde_json::to_string(&spec).unwrap();
    let spec: PackageSpec = serde_json::from_str(&text).unwrap();
    let fp = spec.build("U").unwrap();
    assert_eq!(fp.pads[0].shape, u());
    let mut b = Board::new("t", 30.0, 20.0);
    b.add_footprint(fp);
    for (side, rot) in [(Side::Top, 0u8), (Side::Top, 1), (Side::Top, 2), (Side::Bottom, 0), (Side::Bottom, 3)] {
        b.set_part(Part { refdes: "X1".into(), value: String::new(), footprint: "U".into(), pos: p(15.0, 10.0), rot, side }).unwrap();
        let q = &b.pads[0];
        // the tip of an arm, followed by hand: mirrored on the bottom, then turned
        let tip = p(1.0 + 3.3, 1.1);
        let tip = parts::rotate(if side == Side::Bottom { p(-tip.x, tip.y) } else { tip }, rot);
        assert!(q.covers(p(15.0 + tip.x, 10.0 + tip.y), 0.0), "{side:?} {rot}");
        let notch = parts::rotate(p(if side == Side::Bottom { -3.0 } else { 3.0 }, 0.0), rot);
        assert!(!q.covers(p(15.0 + notch.x, 10.0 + notch.y), 0.0), "{side:?} {rot}");
    }
    // the board file keeps it
    let back: Board = serde_json::from_str(&serde_json::to_string(&b).unwrap()).unwrap();
    assert_eq!(back.pads[0].shape, b.pads[0].shape);
    // a hole in it is refused with a reason
    let PackageSpec::Explicit { mut pads, holes } = spec else { panic!() };
    pads[0].drill = Some(0.5);
    assert!(PackageSpec::Explicit { pads, holes }.build("U").unwrap_err().contains("穴"));
}

#[test]
fn the_drc_measures_to_the_outline_not_to_its_box() {
    let small = PadShape::Rect { w: 0.8, h: 0.6 };
    let at = |x: f64, y: f64| board(vec![pad(p(10.0, 10.0), u(), "A", "X1"), pad(p(x, y), small, "B", "X2")]);
    let near = |b: &Board| drc::check(b).iter().filter(|v| v.message.contains("間隔")).count();
    // in the middle of the notch: 0.4 mm to each arm
    assert_eq!(near(&at(12.5, 10.0)), 0, "{:?}", drc::check(&at(12.5, 10.0)));
    // 0.05 mm from the upper arm
    assert_eq!(near(&at(12.5, 10.35)), 1);
    // on the arm: a short
    let c = at(12.5, 11.0);
    assert!(!drc::check(&c).is_empty());
    // a track of the net that ends in the notch does not join the pad; one that ends on an arm does
    let joined = |end: Point| {
        let mut b = board(vec![pad(p(10.0, 10.0), u(), "A", "X1"), pad(p(20.0, 10.0), small, "A", "X2")]);
        b.tracks.push(Track { side: Side::Top, a: p(20.0, 10.0), b: end, width: 0.2 });
        let c = connectivity(&b);
        c.pad_group(0) == c.pad_group(1)
    };
    assert!(!joined(p(12.0, 10.0)) && joined(p(12.5, 11.0)));
}

#[test]
fn a_pour_goes_into_the_notch_and_keeps_its_distance() {
    let mut b = board(vec![pad(p(10.0, 10.0), u(), "A", "X1"), pad(p(22.0, 10.0), PadShape::Circle { d: 1.0 }, "GND", "X2")]);
    b.zones.push(Zone::new("GND", Side::Top, vec![p(1.0, 1.0), p(29.0, 1.0), p(29.0, 19.0), p(1.0, 19.0)]));
    let c = b.zones[0].clearance.max(b.rules.min_clearance);
    let fills = zonefill::merged_fills(&b, &connectivity(&b));
    let copper = |q: Point| fills.iter().any(|(_, _, s)| s.iter().any(|f| geom::inside_polygon(&f.outer, q) && !f.holes.iter().any(|h| geom::inside_polygon(h, q))));
    assert!(copper(p(12.5, 10.0)), "the notch is wide enough for the pour (clearance {c})");
    let PadShape::Poly(o) = b.pads[0].shape else { panic!() };
    let mut least = f64::MAX;
    for i in 0..=80 {
        for j in 0..=80 {
            let q = p(8.0 + i as f64 * 0.1, 6.0 + j as f64 * 0.1);
            if copper(q) {
                least = least.min(o.distance(p(q.x - 10.0, q.y - 10.0)));
            }
        }
    }
    assert!(least >= c - 1e-3 && least < c + 0.1, "{least} for {c}");
}

#[test]
fn the_router_reaches_the_pad_and_the_pin_in_its_notch() {
    let small = PadShape::Rect { w: 0.4, h: 0.4 };
    let mut b = board(vec![pad(p(10.0, 10.0), u(), "A", "X1"), pad(p(11.3, 10.0), small, "B", "X2"), pad(p(22.0, 14.0), small, "A", "X3"), pad(p(22.0, 6.0), small, "B", "X4"), pad(p(4.0, 10.0), small, "A", "X5")]);
    let report = autoroute(&mut b, &RouteOptions::default(), None);
    assert!(ratsnest::ratsnest(&b).is_empty(), "{report:?}");
    let found = drc::check(&b);
    assert!(found.is_empty(), "{found:?}");
    // the tracks end well in the polygon, not along its edge
    let ends: Vec<Point> = b.tracks.iter().flat_map(|t| [t.a, t.b]).filter(|q| b.pads[0].covers(*q, 0.0)).collect();
    assert!(ends.len() >= 2 && ends.iter().any(|q| b.pads[0].covers(*q, -0.1)), "{ends:?}");
    // finished (teardrops, fillets) it is still clean
    let found = drc::check_final(&b);
    assert!(found.is_empty(), "{found:?}");
}

#[test]
fn the_gerber_has_the_outline_and_reads_back_the_same() {
    let b = board(vec![pad(p(10.0, 10.0), u(), "A", "X1")]);
    let text = gerber::copper(&b, Side::Top);
    assert!(text.contains("%AMPoly10*\n4,1,8,\n-0.500000,-1.500000,\n") && text.contains("%ADD10Poly10*%"), "{text}");
    let prims = parse_gerber(&text).unwrap();
    assert!(prims.iter().any(|q| matches!(q, Prim::Flash { ap: Aperture::Poly(o), at, .. } if PadShape::Poly(*o) == u() && *at == p(10.0, 10.0))), "{prims:?}");
    // the picture of the copper and of the mask opening (0.05 mm out on every side, or what the rules say)
    let f = Frame { x0: 5.0, y1: 15.0, px: 50.0, w: 600, h: 500 };
    let area = |t: &str| rasterize(&parse_gerber(t).unwrap(), &f).iter().filter(|v| **v > 127).count() as f64 / 2500.0;
    assert!((area(&text) - u().area()).abs() < 0.1, "{}", area(&text));
    let e = b.rules.mask_expansion;
    let mask = area(&gerber::mask(&b, Side::Top));
    assert!((mask - u().grown(e).area()).abs() < 0.3 && (e == 0.0 || mask > u().area() + 0.1), "{mask} {e}");
}

/// The finish's polygons at the first pad (near it, as the other end of a track has its own).
fn fillets(b: &Board) -> Vec<Vec<Point>> {
    let f = smooth::finished(b).unwrap();
    f.patches.into_iter().map(|q| q.outline).filter(|o| o.iter().any(|q| b.pads[0].covers(*q, 0.1))).collect()
}

/// A pad of the outline at (15, 10) with a track of width `w` from `from` to `to`, both from the pad's position.
fn with_track(s: PadShape, from: Point, to: Point, w: f64) -> Board {
    let mut b = board(vec![pad(p(15.0, 10.0), s, "A", "X1")]);
    b.tracks.push(Track { side: Side::Top, a: p(15.0 + from.x, 10.0 + from.y), b: p(15.0 + to.x, 10.0 + to.y), width: w });
    b
}

fn area(o: &[Point]) -> f64 {
    geom::signed_area(o).abs()
}

#[test]
fn a_track_out_of_any_side_gets_the_fillets_of_a_rectangle() {
    // a 2 mm square as a rectangle, as a polygon, and as a polygon turned by 30° with its track: the same copper
    let rect = fillets(&with_track(PadShape::Rect { w: 2.0, h: 2.0 }, p(0.0, 0.0), p(0.0, 5.0), 0.3));
    let square = Shape::rect(-1.0, -1.0, 1.0, 1.0, 0.0);
    let poly = |s: &Shape| PadShape::Poly(PolyPad::new(s).unwrap());
    let same = fillets(&with_track(poly(&square), p(0.0, 0.0), p(0.0, 5.0), 0.3));
    let (sin, cos) = 30f64.to_radians().sin_cos();
    let turn = |q: Point| p(q.x * cos - q.y * sin, q.x * sin + q.y * cos);
    let slanted = Shape::from_points(&square.flatten().into_iter().map(turn).collect::<Vec<_>>());
    let turned = fillets(&with_track(poly(&slanted), p(0.0, 0.0), turn(p(0.0, 5.0)), 0.3));
    assert_eq!((rect.len(), same.len(), turned.len()), (1, 1, 1));
    assert!((area(&rect[0]) - area(&same[0])).abs() < 1e-6 && (area(&rect[0]) - area(&turned[0])).abs() < 1e-4, "{} {} {}", area(&rect[0]), area(&same[0]), area(&turned[0]));
    // at a slant: both corners are filled, the arcs smooth into the track and the side (no point deeper in the pad than the overlap)
    let b = with_track(poly(&square), p(0.0, 0.0), p(2.5, 5.0), 0.3);
    let f = fillets(&b);
    assert_eq!(f.len(), 1);
    let PadShape::Poly(o) = b.pads[0].shape else { panic!() };
    assert!(f[0].iter().all(|q| o.distance(p(q.x - 15.0, q.y - 10.0)) > -0.03), "{f:?}");
    assert!(area(&f[0]) > 0.03 && drc::check_final(&b).is_empty());
}

#[test]
fn a_fillet_keeps_to_its_own_side_of_a_corner_and_of_a_notch() {
    // out of a round side: it touches the arc
    let d = Shape { verts: vec![Vertex::line(p(-1.0, -1.5)), Vertex { p: p(0.0, -1.5), arc_mid: Some(p(1.5, 0.0)) }, Vertex::line(p(0.0, 1.5)), Vertex::line(p(-1.0, 1.5))] };
    let b = with_track(PadShape::Poly(PolyPad::new(&d).unwrap()), p(0.0, 0.0), p(5.0, 0.0), 0.3);
    let f = fillets(&b);
    assert_eq!(f.len(), 1);
    let (lo, hi) = f[0].iter().fold((f64::MAX, f64::MIN), |(l, h), q| (l.min(q.y), h.max(q.y)));
    assert!((lo + hi - 20.0).abs() < 1e-3 && hi - lo > 0.6, "the same on both sides: {lo} {hi}");
    // 0.05 mm of room to the corner above, plenty below: only below
    let b = with_track(PadShape::Poly(PolyPad::new(&Shape::rect(-1.0, -1.0, 1.0, 1.0, 0.0)).unwrap()), p(0.0, 0.8), p(5.0, 0.8), 0.3);
    let f = fillets(&b);
    assert_eq!(f.len(), 1);
    assert!(f[0].iter().all(|q| q.y <= 10.95 + 1e-6) && f[0].iter().any(|q| q.y < 10.3), "{f:?}");
    // out of the bottom of the U's notch (1.4 mm high): in it, up to the arms at most, and a pad across the notch keeps its distance
    let mut b = with_track(u(), p(0.0, 0.0), p(6.0, 0.0), 0.3);
    let f = fillets(&b);
    assert_eq!(f.len(), 1);
    assert!(f[0].iter().all(|q| (q.y - 10.0).abs() <= 0.7 + 1e-6 && q.x < 17.0), "{f:?}");
    b.pads.push(pad(p(16.2, 10.4), PadShape::Rect { w: 0.2, h: 0.2 }, "B", "X2"));
    assert!(drc::check_final(&b).len() <= drc::check(&b).len());
    // a wide track that ends just inside a long side is not made narrow
    let b = with_track(u(), p(-0.3, 0.0), p(-6.0, 0.0), 1.0);
    let done = smooth::finished(&b).unwrap();
    assert!(done.board.tracks.iter().all(|t| t.width > 0.99), "{:?}", done.board.tracks);
}
