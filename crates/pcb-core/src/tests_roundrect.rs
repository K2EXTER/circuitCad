//! Pads with rounded corners (`PadShape::RoundRect`): the DRC, the pour clearance, the Gerber files and the footprints.

use crate::gerber_view::{parse_gerber, rasterize, Aperture, Frame, Prim};
use crate::package::{PackageSpec, PadSpec};
use crate::*;

fn two_pads(shape: PadShape, off: f64) -> Board {
    let mut b = Board::new("t", 30.0, 20.0);
    for (k, (x, net)) in [(10.0, "A"), (10.0 + off, "B")].into_iter().enumerate() {
        let mut p = Pad::new(Point::new(x, 10.0 + if k == 1 { off } else { 0.0 }), shape, None, Side::Top);
        p.net = net.into();
        b.pads.push(p);
    }
    b
}

#[test]
fn the_shape_knows_its_corner_area_and_inside() {
    let s = PadShape::RoundRect { w: 2.0, h: 1.0, r: ROUNDRECT_DEFAULT };
    assert!((s.corner_radius() - 0.25).abs() < 1e-12);
    assert!((s.area() - (2.0 - (4.0 - std::f64::consts::PI) * 0.0625)).abs() < 1e-12);
    // the very corner of the box is outside, a point just in from it is inside
    assert!(!s.contains(0.99, 0.49, 0.0) && s.contains(0.8, 0.3, 0.0));
    // shrunk by a margin: a sharp rectangle keeps its corner (rounded only by what is left of r)
    let sharp = PadShape::Rect { w: 2.0, h: 1.0 };
    assert!(sharp.contains(0.89, 0.39, 0.1) && !sharp.contains(0.91, 0.0, 0.1));
    // turned and grown: the corners stay concentric
    assert_eq!(s.rotated90(), PadShape::RoundRect { w: 1.0, h: 2.0, r: ROUNDRECT_DEFAULT });
    let g = s.grown(0.05);
    assert!((g.corner_radius() - 0.30).abs() < 1e-9 && (g.size().0 - 2.1).abs() < 1e-12);
}

#[test]
fn rounded_corners_give_the_drc_more_room_diagonally() {
    // two 1 mm pads corner to corner, 0.08 mm apart in x and y: sharp corners are 0.11 mm apart (under the 0.15 mm clearance),
    // rounded ones (r = 0.25 mm) 0.32 mm
    let sharp = drc::check(&two_pads(PadShape::Rect { w: 1.0, h: 1.0 }, 1.08));
    let round = drc::check(&two_pads(PadShape::RoundRect { w: 1.0, h: 1.0, r: ROUNDRECT_DEFAULT }, 1.08));
    assert!(round.len() < sharp.len(), "sharp {sharp:?}\nround {round:?}");
    // side by side the faces are straight: the same gap either way
    let a = drc::check(&two_pads(PadShape::Rect { w: 1.0, h: 1.0 }, 0.0));
    let b = drc::check(&two_pads(PadShape::RoundRect { w: 1.0, h: 1.0, r: ROUNDRECT_DEFAULT }, 0.0));
    assert_eq!(a.len(), b.len());
}

#[test]
fn the_pour_keeps_clear_round_the_corner_not_square() {
    // the clearance outline of a rectangle is rounded at its corners (radius r + c, at most `CLEARANCE_CORNER`): no point of
    // it is nearer than the clearance to the pad, the straight sides (between the arcs' ends) are at it, and a corner is further off only
    // by what the smaller radius takes ((√2 − 1) × (r + c − R) on the diagonal)
    let pos = Point::new(5.0, 5.0);
    let c = 0.2;
    for (shape, big) in [(PadShape::Rect { w: 2.0, h: 1.0 }, 0.2f64), (PadShape::RoundRect { w: 2.0, h: 1.0, r: ROUNDRECT_DEFAULT }, 0.45)] {
        let path = zonefill::pad_path(pos, shape, c);
        assert!(path.len() > 4, "{shape:?}: {}", path.len());
        let r = shape.corner_radius();
        let excess = (2f64.sqrt() - 1.0) * (big - big.min(zonefill::CLEARANCE_CORNER));
        let mut nearest = f64::MAX;
        for q in &path {
            let (dx, dy) = ((q[0] - pos.x).abs() - (1.0 - r), (q[1] - pos.y).abs() - (0.5 - r));
            let d = dx.max(0.0).hypot(dy.max(0.0)) - r;
            assert!(d >= c - 1e-9 && d <= c + excess + 1e-9, "{shape:?}: {q:?} is {d} from the pad");
            nearest = nearest.min(d);
        }
        // (the vertices are on the corners' arcs: a sharp pad's, of radius c, are all at the clearance)
        assert!(big > zonefill::CLEARANCE_CORNER || (nearest - c).abs() < 1e-9, "{shape:?}: {nearest}");
    }
    // the pad itself (no clearance) of a sharp rectangle is still its 4 corners
    assert_eq!(zonefill::pad_path(pos, PadShape::Rect { w: 2.0, h: 1.0 }, 0.0).len(), 4);
}

#[test]
fn the_gerber_writes_a_macro_and_reads_back_rounded() {
    let mut b = Board::new("t", 30.0, 20.0);
    b.pads.push(Pad::new(Point::new(10.0, 10.0), PadShape::RoundRect { w: 2.0, h: 1.0, r: ROUNDRECT_DEFAULT }, None, Side::Top));
    let g = gerber::copper(&b, Side::Top);
    assert!(g.contains("%AMRoundRect*") && g.contains("RoundRect,2.000000X1.000000X0.250000*%"), "{g}");
    // the mask opening is grown with concentric corners
    assert!(gerber::mask(&b, Side::Top).contains("RoundRect,2.100000X1.100000X0.300000"));
    let prims = parse_gerber(&g).unwrap();
    assert!(prims.iter().any(|p| matches!(p, Prim::Flash { ap: Aperture::RoundRect(w, h, r), .. } if (*w - 2.0).abs() < 1e-9 && (*h - 1.0).abs() < 1e-9 && (*r - 0.25).abs() < 1e-9)));
    // drawn: the middle and the edges are copper, the very corner is not
    let f = Frame { x0: 8.0, y1: 12.0, px: 50.0, w: 200, h: 200 };
    let px = rasterize(&prims, &f);
    let at = |x: f64, y: f64| px[(((12.0 - y) * 50.0) as usize) * 200 + ((x - 8.0) * 50.0) as usize];
    assert_eq!(at(10.0, 10.0), 255);
    assert_eq!(at(10.95, 10.0), 255);
    assert_eq!(at(10.97, 10.47), 0);
    // a sharp rectangle stays a plain aperture with no macro
    let mut s = Board::new("t", 30.0, 20.0);
    s.pads.push(Pad::new(Point::new(10.0, 10.0), PadShape::Rect { w: 2.0, h: 1.0 }, None, Side::Top));
    assert!(!gerber::copper(&s, Side::Top).contains("%AM"));
}

#[test]
fn built_in_and_explicit_smd_pads_are_rounded() {
    let fp = footprints::get("R_0805").unwrap();
    assert!(fp.pads.iter().all(|p| p.shape == PadShape::default_round(p.shape.size().0, p.shape.size().1)), "{:?}", fp.pads);
    // a pin header's square pin 1 (it has a hole) gets only small corners: 0.1 mm, still a square
    let hdr = footprints::get("PinHeader_1x3").unwrap();
    assert_eq!(hdr.pads[0].shape, PadShape::tht_round(1.7, 1.7));
    assert!((hdr.pads[0].shape.corner_radius() - THT_CORNER_RADIUS).abs() < 1e-12);
    let pad = |shape: &str, r: f64| PadSpec { pin: "1".into(), x: 0.0, y: 0.0, shape: shape.into(), w: 1.0, h: 0.6, r, drill: None, slot: 0.0, slot_v: false, poly: vec![] };
    let build = |p: PadSpec| PackageSpec::Explicit { pads: vec![p], holes: vec![] }.build("x").unwrap().pads[0].shape;
    // an explicit surface-mount "rect" is rounded like the built-in ones (no button to press on the board)
    assert_eq!(build(pad("rect", 0.0)), PadShape::default_round(1.0, 0.6));
    assert_eq!(build(pad("roundrect", 0.0)), PadShape::RoundRect { w: 1.0, h: 0.6, r: ROUNDRECT_DEFAULT });
    assert_eq!(build(pad("roundrect", 0.1)), PadShape::RoundRect { w: 1.0, h: 0.6, r: 0.1 });
    // the JSON of a pad without corners has no `r`
    assert!(!serde_json::to_string(&pad("rect", 0.0)).unwrap().contains("\"r\""));
    // an explicit through-hole square is rounded like the built-in one (its corners are only the pin 1 mark)
    assert_eq!(build(PadSpec { drill: Some(0.8), w: 1.6, h: 1.6, ..pad("rect", 0.0) }), PadShape::tht_round(1.6, 1.6));
}

#[test]
fn rounding_a_board_leaves_holes_and_fiducials_alone() {
    let mut b = Board::new("t", 30.0, 20.0);
    b.pads.push(Pad::new(Point::new(5.0, 5.0), PadShape::Rect { w: 1.0, h: 0.6 }, None, Side::Top));
    b.pads.push(Pad::new(Point::new(8.0, 5.0), PadShape::Rect { w: 1.7, h: 1.7 }, Some(1.0), Side::Top));
    let mut fid = Pad::new(Point::new(2.0, 2.0), PadShape::Rect { w: 1.0, h: 1.0 }, None, Side::Top);
    fid.mask_open = 2.0;
    b.pads.push(fid);
    // the through-hole square gets the small corners only with the default; a fiducial is kept
    assert_eq!(b.round_smd_pads(Some(0.25)), 1);
    assert!(matches!(b.pads[1].shape, PadShape::Rect { .. }));
    assert_eq!(b.round_smd_pads(None), 1);
    assert_eq!(b.pads[0].shape, PadShape::default_round(1.0, 0.6));
    assert!(b.pads[1].shape == PadShape::tht_round(1.7, 1.7) && matches!(b.pads[2].shape, PadShape::Rect { .. }));
    assert_eq!(b.round_smd_pads(None), 0);
    assert_eq!(b.pads_to_round(), 0);
}

#[test]
fn the_default_corners_are_a_quarter_of_the_shorter_side_but_at_most_a_quarter_millimetre() {
    // a small pad: 25 % of 0.6 mm = 0.15 mm
    assert!((PadShape::default_round(1.0, 0.6).corner_radius() - 0.15).abs() < 1e-12);
    // a big one: 25 % of 2 mm would be 0.5 mm, the limit keeps 0.25 mm
    assert!((PadShape::default_round(3.0, 2.0).corner_radius() - 0.25).abs() < 1e-12);
    // a board rounded by the default before the limit: its big pads are brought down to it, its small ones and the pads with
    // a ratio of their own are left
    let mut b = Board::new("t", 30.0, 20.0);
    b.pads.push(Pad::new(Point::new(5.0, 5.0), PadShape::RoundRect { w: 3.0, h: 2.0, r: ROUNDRECT_DEFAULT }, None, Side::Top));
    b.pads.push(Pad::new(Point::new(10.0, 5.0), PadShape::RoundRect { w: 1.0, h: 0.6, r: ROUNDRECT_DEFAULT }, None, Side::Top));
    b.pads.push(Pad::new(Point::new(15.0, 5.0), PadShape::RoundRect { w: 3.0, h: 2.0, r: 0.3 }, None, Side::Top));
    assert_eq!(b.pads_to_round(), 1);
    assert_eq!(b.round_smd_pads(None), 1);
    assert!((b.pads[0].shape.corner_radius() - 0.25).abs() < 1e-12);
    assert_eq!(b.pads[1].shape, PadShape::RoundRect { w: 1.0, h: 0.6, r: ROUNDRECT_DEFAULT });
    assert_eq!(b.pads[2].shape, PadShape::RoundRect { w: 3.0, h: 2.0, r: 0.3 });
}
