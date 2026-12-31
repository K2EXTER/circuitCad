use crate::ratsnest::ratsnest;
use crate::smooth::*;
use crate::*;

/// A small pad (a track is not narrowed towards it).
fn pad(b: &mut Board, x: f64, y: f64, net: &str) {
    pad_sized(b, x, y, net, 0.3);
}

fn pad_sized(b: &mut Board, x: f64, y: f64, net: &str, size: f64) {
    let mut p = Pad::new(Point::new(x, y), PadShape::Rect { w: size, h: size }, None, Side::Top);
    p.net = net.into();
    b.pads.push(p);
}

fn trk(a: (f64, f64), z: (f64, f64), w: f64) -> Track {
    Track { side: Side::Top, a: Point::new(a.0, a.1), b: Point::new(z.0, z.1), width: w }
}

/// A right-angle route from (5,5) to (25,20) through (25,5).
fn l_shape() -> Board {
    let mut b = Board::new("t", 40.0, 30.0);
    pad(&mut b, 5.0, 5.0, "A");
    pad(&mut b, 25.0, 20.0, "A");
    b.tracks.push(trk((5.0, 5.0), (25.0, 5.0), 0.25));
    b.tracks.push(trk((25.0, 5.0), (25.0, 20.0), 0.25));
    b
}

#[test]
fn a_right_angle_corner_becomes_an_arc() {
    let mut b = l_shape();
    let r = smooth_tracks(&mut b, &SmoothOptions::default());
    assert_eq!(r, SmoothReport { corners: 1, ..Default::default() });
    assert!(b.tracks.len() >= 5, "two trimmed tracks and at least 3 arc pieces");
    assert!(ratsnest(&b).is_empty(), "still connected");
    assert!(drc::check(&b).is_empty());
    // the old corner point is gone: no track has an end there
    let corner = Point::new(25.0, 5.0);
    assert!(b.tracks.iter().all(|t| t.a.dist(corner) > 0.1 && t.b.dist(corner) > 0.1));
    // the arc cuts the corner: some track ends lie strictly inside it
    let inside = b.tracks.iter().filter(|t| t.a.x < 24.999 && t.a.y > 5.001 && t.a.x > 23.9 && t.a.y < 6.1).count();
    assert!(inside >= 2, "{inside}");
}

#[test]
fn a_straight_join_is_left_alone() {
    let mut b = Board::new("t", 40.0, 30.0);
    pad(&mut b, 5.0, 5.0, "A");
    pad(&mut b, 25.0, 5.0, "A");
    b.tracks.push(trk((5.0, 5.0), (15.0, 5.0), 0.25));
    b.tracks.push(trk((15.0, 5.0), (25.0, 5.0), 0.25));
    assert_eq!(smooth_tracks(&mut b, &SmoothOptions::default()), SmoothReport::default());
    assert_eq!(b.tracks.len(), 2);
}

#[test]
fn a_short_track_gives_a_smaller_radius() {
    let mut b = Board::new("t", 40.0, 30.0);
    pad(&mut b, 5.0, 5.0, "A");
    pad(&mut b, 12.0, 6.0, "A");
    b.tracks.push(trk((5.0, 5.0), (12.0, 5.0), 0.25));
    b.tracks.push(trk((12.0, 5.0), (12.0, 6.0), 0.25)); // 1mm long: half of it is 0.5mm
    let r = smooth_tracks(&mut b, &SmoothOptions { radius: 3.0, ..Default::default() });
    assert_eq!(r.corners, 1);
    assert!(b.tracks[1].a.dist(b.tracks[1].b) >= 0.49, "the short track keeps its other half");
    assert!(ratsnest(&b).is_empty());
}

#[test]
fn a_width_change_is_stepped() {
    let mut b = Board::new("t", 40.0, 30.0);
    // a pad as wide as the track, so that it needs no neck (a track wider than its pad gets one: `a_wide_track_on_a_narrow_pad_...`)
    pad_sized(&mut b, 5.0, 5.0, "A", 0.8);
    pad(&mut b, 25.0, 5.0, "A");
    b.tracks.push(trk((5.0, 5.0), (15.0, 5.0), 0.8));
    b.tracks.push(trk((15.0, 5.0), (25.0, 5.0), 0.25));
    let r = smooth_tracks(&mut b, &SmoothOptions { corners: false, ..Default::default() });
    assert_eq!(r.tapers, 1);
    let mut widths: Vec<f64> = b.tracks.iter().map(|t| t.width).collect();
    widths.sort_by(|a, b| b.partial_cmp(a).unwrap());
    widths.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
    assert!(widths.len() >= 4, "in-between widths exist: {widths:?}");
    assert!(widths.iter().all(|w| *w <= 0.8 && *w >= 0.25));
    assert!(ratsnest(&b).is_empty());
    assert!(drc::check(&b).is_empty());
}

#[test]
fn smoothing_never_adds_rule_breaks() {
    let mut b = l_shape();
    // another net's track in the inside of the corner
    pad(&mut b, 5.0, 25.0, "B");
    pad(&mut b, 24.0, 25.0, "B");
    b.tracks.push(trk((24.55, 5.55), (24.6, 5.6), 0.1));
    let (drc_before, open_before) = (drc::check(&b).len(), ratsnest(&b).len());
    smooth_tracks(&mut b, &SmoothOptions::default());
    assert!(drc::check(&b).len() <= drc_before);
    assert!(ratsnest(&b).len() <= open_before);
}

#[test]
fn a_track_meeting_a_pad_narrows_from_the_pad_width() {
    let mut b = Board::new("t", 40.0, 30.0);
    pad_sized(&mut b, 5.0, 5.0, "A", 1.0);
    pad_sized(&mut b, 25.0, 5.0, "A", 1.0);
    b.tracks.push(trk((5.0, 5.0), (25.0, 5.0), 0.25));
    let r = smooth_tracks(&mut b, &SmoothOptions::default());
    assert_eq!(r.tapers, 2, "one at each pad");
    assert!(b.tracks.iter().any(|t| t.width > 0.8), "starts as wide as the 1mm pad");
    assert!(b.tracks.iter().all(|t| t.width >= 0.25 && t.width <= 1.0 + 1e-9));
    assert!(ratsnest(&b).is_empty());
    assert!(drc::check(&b).is_empty());
    // pressing again changes nothing
    let n = b.tracks.len();
    assert_eq!(smooth_tracks(&mut b, &SmoothOptions::default()), SmoothReport::default());
    assert_eq!(b.tracks.len(), n);
}

#[test]
fn a_short_track_at_a_pad_is_left_as_it_is() {
    let mut b = Board::new("t", 40.0, 30.0);
    pad(&mut b, 5.0, 5.0, "A");
    pad(&mut b, 7.0, 5.0, "A");
    b.tracks.push(trk((5.0, 5.0), (7.0, 5.0), 0.25));
    assert_eq!(smooth_tracks(&mut b, &SmoothOptions::default()).tapers, 0);
}

#[test]
fn a_round_pad_gets_the_teardrop_from_its_centre_not_a_wide_base_beyond_its_edge() {
    let mut b = Board::new("t", 40.0, 30.0);
    let mut p = Pad::new(Point::new(5.0, 5.0), PadShape::Circle { d: 1.6 }, Some(0.8), Side::Top);
    p.net = "A".into();
    b.pads.push(p);
    pad(&mut b, 25.0, 15.0, "A");
    b.tracks.push(trk((5.0, 5.0), (25.0, 15.0), 0.25));
    smooth_tracks(&mut b, &SmoothOptions::default());
    let at_pad: Vec<&Track> = b.tracks.iter().filter(|t| t.a.dist(Point::new(5.0, 5.0)) < 1e-6 || t.b.dist(Point::new(5.0, 5.0)) < 1e-6).collect();
    assert!(at_pad.iter().any(|t| (t.width - 1.6).abs() < 1e-9), "as wide as the pad at its centre");
    assert!(b.tracks.iter().all(|t| t.width <= 1.6 + 1e-9));
    assert!(ratsnest(&b).is_empty());
}

#[test]
fn only_the_selected_track_is_smoothed() {
    let mut b = l_shape();
    // a second right-angle route, far away
    pad(&mut b, 5.0, 25.0, "B");
    pad(&mut b, 20.0, 28.0, "B");
    b.tracks.push(trk((5.0, 25.0), (20.0, 25.0), 0.25));
    b.tracks.push(trk((20.0, 25.0), (20.0, 28.0), 0.25));
    let r = smooth_selected(&mut b, &SmoothOptions::default(), &[2]);
    assert_eq!(r.corners, 1);
    // the first route's corner is untouched
    assert!(b.tracks.iter().any(|t| t.a == Point::new(25.0, 5.0) || t.b == Point::new(25.0, 5.0)));
    assert!(b.tracks.iter().all(|t| t.a != Point::new(20.0, 25.0) && t.b != Point::new(20.0, 25.0)));
    assert_eq!(smooth_selected(&mut b, &SmoothOptions::default(), &[]), SmoothReport::default());
}

/// Two tracks leaving a small pad at 30 degrees from each other.
fn fork_board() -> Board {
    let mut b = Board::new("t", 40.0, 30.0);
    pad(&mut b, 5.0, 15.0, "A");
    let a = 15f64.to_radians();
    b.tracks.push(trk((5.0, 15.0), (5.0 + 10.0 * a.cos(), 15.0 + 10.0 * a.sin()), 0.25));
    b.tracks.push(trk((5.0, 15.0), (5.0 + 10.0 * a.cos(), 15.0 - 10.0 * a.sin()), 0.25));
    pad(&mut b, 5.0 + 10.0 * a.cos(), 15.0 + 10.0 * a.sin(), "A");
    pad(&mut b, 5.0 + 10.0 * a.cos(), 15.0 - 10.0 * a.sin(), "A");
    b
}

#[test]
fn the_notch_between_two_tracks_at_a_sharp_angle_is_filled_with_a_concave_round_end() {
    let mut b = fork_board();
    b.finish = Finish { corners: false, tapers: false, forks: false, ..Default::default() };
    assert!(finished(&b).is_none(), "off: the board is used as it is");
    b.finish = Finish { corners: false, tapers: false, forks: true, ..Default::default() };
    let before = b.tracks.clone();
    let f = finished(&b).unwrap();
    assert_eq!(f.patches.len(), 1);
    assert!(f.board.tracks.iter().zip(&before).all(|(x, y)| x.a == y.a && x.b == y.b), "the routes are not changed");
    let poly = &f.patches[0].outline;
    // the free circle (radius = track width) that touches both tracks' edges: the patch does not reach into it
    let theta = 15f64.to_radians();
    let centre = Point::new(5.0 + (0.25 + 0.125) / theta.sin(), 15.0);
    assert!(!geom::inside_polygon(poly, centre), "the circle stays free");
    assert!(poly.iter().all(|p| p.dist(centre) >= 0.25 - 1e-9), "no corner of the patch inside the circle");
    // but the notch between the tip and the circle is filled
    assert!(geom::inside_polygon(poly, Point::new(5.0 + 0.9, 15.0)));
    assert!(ratsnest(&f.board).is_empty());
    assert!(drc::check_final(&b).is_empty());
    // the Gerber file has the patch as a region; with the finish off it does not
    assert!(gerber::copper(&b, Side::Top).contains("G36*"));
    b.finish.forks = false;
    assert!(!gerber::copper(&b, Side::Top).contains("G36*"));
}

#[test]
fn the_finish_follows_the_tracks_when_they_move() {
    let mut b = fork_board();
    b.finish = Finish { corners: true, tapers: false, forks: false, ..Default::default() };
    b.tracks.push(trk((30.0, 5.0), (38.0, 5.0), 0.25));
    b.tracks.push(trk((38.0, 5.0), (38.0, 12.0), 0.25));
    let n = finished(&b).unwrap().board.tracks.len();
    assert!(n > b.tracks.len(), "the corner is rounded in the derived tracks only");
    assert_eq!(b.tracks.len(), 4, "the board's own tracks are as drawn");
    b.tracks[3].b = Point::new(38.0, 14.0);
    assert!(finished(&b).unwrap().board.tracks.len() >= n, "worked out again for the moved track");
}

#[test]
fn two_tracks_at_a_wide_angle_are_not_a_fork() {
    let mut b = Board::new("t", 40.0, 30.0);
    pad(&mut b, 5.0, 15.0, "A");
    b.tracks.push(trk((5.0, 15.0), (15.0, 25.0), 0.25));
    b.tracks.push(trk((5.0, 15.0), (15.0, 5.0), 0.25)); // 90 degrees apart
    
}

#[test]
fn smoothing_one_selected_track_leaves_the_other_alone_even_on_a_shared_pad() {
    let mut b = fork_board(); // tracks 0 and 1 leave the same pad
    let lower_end = b.tracks[1].b;
    let n = b.tracks.len();
    smooth_selected(&mut b, &SmoothOptions { corners: false, ..Default::default() }, &[0]);
    assert_eq!(b.tracks[1].a, Point::new(5.0, 15.0), "the other track is untouched");
    assert_eq!(b.tracks[1].b, lower_end);
    assert!(b.tracks.len() >= n);
    // nothing new was added near the other track's far end
    assert!(b.tracks[n..].iter().all(|t| t.a.dist(lower_end) > 1.0 && t.b.dist(lower_end) > 1.0));
}

#[test]
fn two_tracks_from_one_pad_point_do_not_get_overlapping_teardrops() {
    let mut b = fork_board();
    for p in &mut b.pads {
        p.shape = PadShape::Rect { w: 1.0, h: 1.0 };
    }
    let n = b.tracks.len();
    smooth_tracks(&mut b, &SmoothOptions { corners: false, ..Default::default() });
    // no teardrop at the shared pad (5, 15), only at the two far pads (one each)
    let near = b.tracks[n..].iter().filter(|t| t.a.dist(Point::new(5.0, 15.0)) < 1.5 || t.b.dist(Point::new(5.0, 15.0)) < 1.5).count();
    assert_eq!(near, 0);
    assert!(b.tracks.len() > n, "the far pads still get theirs");
}

#[test]
fn an_excluded_net_is_left_as_drawn_and_the_other_is_finished() {
    let mut b = l_shape(); // net A
    pad(&mut b, 5.0, 25.0, "B");
    pad(&mut b, 20.0, 28.0, "B");
    b.tracks.push(trk((5.0, 25.0), (20.0, 25.0), 0.25));
    b.tracks.push(trk((20.0, 25.0), (20.0, 28.0), 0.25));
    b.net_classes.push(NetClass { name: "A".into(), nets: vec!["A".into()], finish: FinishOverride::off(), ..Default::default() });
    let r = smooth_tracks(&mut b, &SmoothOptions::default());
    assert_eq!(r.corners, 1, "only net B's corner");
    assert!(b.tracks.iter().any(|t| t.a == Point::new(25.0, 5.0) || t.b == Point::new(25.0, 5.0)), "net A's corner is still sharp");
    // the same in the live finish
    let mut c = l_shape();
    c.net_classes.push(NetClass { name: "A".into(), nets: vec!["A".into()], finish: FinishOverride::off(), ..Default::default() });
    assert_eq!(finished(&c).unwrap().board.tracks.len(), c.tracks.len(), "nothing is added for an excluded net");
}

fn t_board(split: bool) -> Board {
    let mut b = Board::new("t", 40.0, 30.0);
    pad(&mut b, 5.0, 15.0, "A");
    pad(&mut b, 25.0, 15.0, "A");
    pad(&mut b, 15.0, 25.0, "A");
    if split {
        b.tracks.push(trk((5.0, 15.0), (15.0, 15.0), 0.25));
        b.tracks.push(trk((15.0, 15.0), (25.0, 15.0), 0.25));
    } else {
        b.tracks.push(trk((5.0, 15.0), (25.0, 15.0), 0.25));
    }
    b.tracks.push(trk((15.0, 15.0), (15.0, 25.0), 0.25)); // the branch ends on the trunk
    b.finish = Finish { corners: false, tapers: false, forks: true, ..Default::default() };
    b
}

#[test]
fn both_corners_of_a_t_get_a_concave_fillet() {
    for split in [false, true] {
        let b = t_board(split);
        let f = finished(&b).unwrap();
        assert_eq!(f.patches.len(), 2, "split = {split}: one corner on each side of the branch");
        // the corner on the right: apex (15.125, 15.125), fillet radius 0.5, so the free circle is centred at (15.625, 15.625)
        let right = f.patches.iter().find(|p| p.outline.iter().any(|q| q.x > 15.2)).unwrap();
        assert!(geom::inside_polygon(&right.outline, Point::new(15.2, 15.2)), "the corner is filled");
        assert!(!geom::inside_polygon(&right.outline, Point::new(15.625, 15.625)), "the arc stays free");
        assert!(right.outline.iter().all(|q| q.dist(Point::new(15.625, 15.625)) >= 0.5 - 1e-6 || q.y < 15.2 || q.x < 15.2 || q.dist(Point::new(15.125, 15.125)) < 0.2), "no corner of the fill reaches into the circle");
        assert!(ratsnest(&f.board).is_empty());
        assert!(drc::check_final(&b).is_empty());
        assert!(gerber::copper(&b, Side::Top).contains("G36*"));
    }
}

#[test]
fn a_trunk_drawn_in_short_pieces_still_gets_its_fillets() {
    // the trunk is cut at 14.8 and 15.2 (joints with nothing else on them): the pieces next to the branch are 0.2 long, the run is not
    let mut b = Board::new("t", 40.0, 30.0);
    for (x, y) in [(5.0, 15.0), (25.0, 15.0), (15.0, 25.0)] {
        pad(&mut b, x, y, "A");
    }
    for (a, c) in [(5.0, 14.8), (14.8, 15.0), (15.0, 15.2), (15.2, 25.0)] {
        b.tracks.push(trk((a, 15.0), (c, 15.0), 0.25));
    }
    b.tracks.push(trk((15.0, 15.0), (15.0, 25.0), 0.25));
    b.finish = Finish { corners: false, tapers: false, forks: true, ..Default::default() };
    let f = finished(&b).unwrap();
    assert_eq!(f.patches.len(), 2, "one corner on each side of the branch");
    assert!(drc::check_final(&b).is_empty());
}

#[test]
fn a_plain_corner_is_not_a_junction_fillet() {
    let mut b = l_shape();
    b.finish = Finish { corners: false, tapers: false, forks: true, ..Default::default() };
    assert!(finished(&b).unwrap().patches.is_empty());
}

#[test]
fn a_corner_in_the_live_finish_is_a_band_of_the_exact_arc() {
    let mut b = l_shape();
    b.finish = Finish { corners: true, tapers: false, forks: false, slots: false, radius: 1.0 };
    let f = finished(&b).unwrap();
    assert_eq!(f.patches.len(), 1);
    // the corner (25, 5) is cut by a circle of radius 1 centred at (24, 6): every point of the band lies between the
    // circles of radius 1 - 0.125 and 1 + 0.125 (the track is 0.25 wide), and the band follows them closely
    let c = Point::new(24.0, 6.0);
    let ds: Vec<f64> = f.patches[0].outline.iter().map(|p| p.dist(c)).collect();
    assert!(ds.iter().all(|d| (d - 0.875).abs() < 1e-9 || (d - 1.125).abs() < 1e-9), "{ds:?}");
    assert!(ds.len() >= 20, "sampled finely: {}", ds.len());
    // the tracks that keep it connected are few, and the board is still one piece
    assert!(f.board.tracks.len() <= 8, "two trimmed tracks and a coarse chain");
    assert!(ratsnest(&f.board).is_empty());
    assert!(drc::check_final(&b).is_empty());
}

#[test]
fn a_short_lead_that_turns_still_gets_a_shorter_teardrop() {
    let mut b = Board::new("t", 40.0, 30.0);
    pad_sized(&mut b, 5.0, 5.0, "A", 1.0);
    pad_sized(&mut b, 6.6, 15.0, "A", 1.0);
    // 1.6 mm out of the pad, then up to the other pad: less than the full teardrop (1.5 x the width step) beside the pad
    b.tracks.push(trk((5.0, 5.0), (6.6, 5.0), 0.25));
    b.tracks.push(trk((6.6, 5.0), (6.6, 15.0), 0.25));
    let before = b.tracks.len();
    let r = smooth_tracks(&mut b, &SmoothOptions { corners: false, ..Default::default() });
    assert!(r.tapers >= 1, "{r:?}");
    assert!(b.tracks.len() > before);
    assert!(b.tracks.iter().any(|t| t.width > 0.8), "starts as wide as the pad");
    assert!(ratsnest(&b).is_empty());
    assert!(drc::check(&b).is_empty(), "{:?}", drc::check(&b));
    // the teardrop does not run past the corner
    assert!(b.tracks.iter().filter(|t| t.width > 0.3).all(|t| t.a.x <= 6.6 + 1e-9 && t.b.x <= 6.6 + 1e-9));
}

#[test]
fn the_fillets_at_a_pad_stay_within_the_pads_edge_and_reach_its_corner_where_there_is_room_up_to_the_largest() {
    let mut b = Board::new("t", 40.0, 30.0);
    pad_sized(&mut b, 5.0, 5.0, "A", 1.0);
    pad_sized(&mut b, 5.1, 12.0, "A", 1.0);
    // the track starts 0.1 mm to the side of the pad's centre
    b.tracks.push(trk((5.1, 5.0), (5.1, 12.0), 0.25));
    let f = finished(&b).unwrap();
    assert!(!f.patches.is_empty(), "a fillet polygon");
    // every point of the polygon at the first pad lies within the pad's width (4.5 .. 5.5): on the far side the
    // fillet reaches the pad's corner (0.275 mm of room), on the near side it is the largest one (0.4 mm) from the track
    let near: Vec<&Point> = f.patches.iter().flat_map(|p| p.outline.iter()).filter(|p| p.y < 8.0).collect();
    assert!(near.iter().all(|p| p.x >= 4.5 - 1e-6 && p.x <= 5.5 + 1e-6), "{near:?}");
    let (lo, hi) = near.iter().fold((f64::MAX, f64::MIN), |(l, h), p| (l.min(p.x), h.max(p.x)));
    assert!((lo - (5.1 - 0.125 - crate::smooth::MAX_FILLET)).abs() < 1e-6 && (hi - 5.5).abs() < 1e-6, "{lo} {hi}");
    // the track itself is left as it is
    assert_eq!(f.board.tracks.len(), b.tracks.len());
}

#[test]
fn a_fillet_is_concave_and_its_base_is_flat_on_the_pads_edge() {
    let mut b = Board::new("t", 40.0, 30.0);
    // a 1.025 x 1.4 mm pad (an 0805) with a track leaving through its top edge (y = 5.7), 0.25 mm wide
    let mut p = Pad::new(Point::new(5.0, 5.0), PadShape::Rect { w: 1.025, h: 1.4 }, None, Side::Top);
    p.net = "A".into();
    b.pads.push(p);
    pad_sized(&mut b, 5.0, 14.0, "A", 1.0);
    b.tracks.push(trk((5.0, 5.0), (5.0, 14.0), 0.25));
    let f = finished(&b).unwrap();
    let patch = f.patches.iter().find(|p| p.outline.iter().any(|q| q.y < 8.0)).expect("the fillet at the first pad");
    // the pad's edge is at y = 5.7 (above the track's end): the base lies on it, as wide as the pad (corner to corner)
    let on_edge: Vec<&Point> = patch.outline.iter().filter(|q| (q.y - 5.7).abs() < 1e-6).collect();
    let (x0, x1) = on_edge.iter().fold((f64::MAX, f64::MIN), |(l, h), q| (l.min(q.x), h.max(q.x)));
    assert!((x0 - (5.0 - 0.5125)).abs() < 1e-6 && (x1 - (5.0 + 0.5125)).abs() < 1e-6, "{x0} {x1}");
    // no part sticks out of the pad's width
    assert!(patch.outline.iter().all(|q| (q.x - 5.0).abs() <= 0.5125 + 1e-6));
    // the arc is concave: the middle of the chord from the pad's corner to the track's edge is free of copper, and a
    // point close to the sharp corner between the pad's edge and the track is copper
    let r = 0.3875; // the room to the corner: half the pad's width less half the track's
    let chord_mid = Point::new(5.0 - 0.125 - r / 2.0, 5.7 + r / 2.0);
    assert!(!crate::geom::inside_polygon(&patch.outline, chord_mid), "{chord_mid:?} should be free");
    let corner = Point::new(5.0 - 0.125 - 0.05, 5.7 + 0.05);
    assert!(crate::geom::inside_polygon(&patch.outline, corner), "{corner:?} should be copper");
}

#[test]
fn on_a_pad_with_rounded_corners_the_fillets_stay_on_the_flat_part_of_its_edge() {
    let mut b = Board::new("t", 40.0, 30.0);
    // a 2 x 3 mm pad with corners of 0.5 mm (25 % of 2 mm): the top edge (y = 6.5) is flat from x = 4.5 to 5.5
    let mut p = Pad::new(Point::new(5.0, 5.0), PadShape::RoundRect { w: 2.0, h: 3.0, r: 0.25 }, None, Side::Top);
    p.net = "A".into();
    b.pads.push(p);
    pad_sized(&mut b, 5.0, 14.0, "A", 1.0);
    b.tracks.push(trk((5.0, 5.0), (5.0, 14.0), 0.6));
    let f = finished(&b).unwrap();
    let patch = f.patches.iter().find(|p| p.outline.iter().any(|q| q.y < 8.0)).expect("the fillet at the first pad");
    // nothing reaches into the rounded corners (|x - 5| > 0.5 there), where the pad's edge falls away below y = 6.5
    assert!(patch.outline.iter().all(|q| (q.x - 5.0).abs() <= 0.5 + 1e-6), "{:?}", patch.outline);
    // the fillets are as big as the flat part leaves room for: 0.5 - 0.3 = 0.2 mm on each side
    let (x0, x1) = patch.outline.iter().fold((f64::MAX, f64::MIN), |(l, h), q| (l.min(q.x), h.max(q.x)));
    assert!((x0 - 4.5).abs() < 1e-6 && (x1 - 5.5).abs() < 1e-6, "{x0} {x1}");
}

#[test]
fn two_tracks_leaving_one_pad_side_by_side_get_one_round_arch_between_them() {
    let mut b = Board::new("t", 40.0, 30.0);
    let mut p = Pad::new(Point::new(5.0, 5.0), PadShape::Rect { w: 1.025, h: 1.4 }, None, Side::Top);
    p.net = "A".into();
    b.pads.push(p);
    for x in [4.6125, 5.3875] {
        pad_sized(&mut b, x, 14.0, "A", 1.0);
    }
    // flush with the pad's two sides (corner points): centres 0.3875 either side, 0.25 wide: a gap of 0.525 between them
    b.tracks.push(trk((4.6125, 5.0), (4.6125, 14.0), 0.25));
    b.tracks.push(trk((5.3875, 5.0), (5.3875, 14.0), 0.25));
    let f = finished(&b).unwrap();
    let at_pad: Vec<&Patch> = f.patches.iter().filter(|p| p.outline.iter().any(|q| q.y < 8.0)).collect();
    assert_eq!(at_pad.len(), 2, "one for each track");
    let inside = |q: Point| at_pad.iter().any(|p| crate::geom::inside_polygon(&p.outline, q));
    // the gap is 0.525: each inner fillet is 0.2625 and together they leave a half circle free (the half towards the
    // pad), its centre on the axis between the tracks 0.2625 beyond the pad's edge (y = 5.7)
    let (cx, cy, r) = (5.0, 5.7 + 0.2625, 0.2625);
    assert!(!inside(Point::new(cx, cy - 0.1 * r)), "the middle of the arch is free");
    assert!(!inside(Point::new(cx, 5.7 + 0.02)), "right at the pad's edge in the middle, the top of the arch, is free");
    assert!(inside(Point::new(cx - 0.9 * r, 5.7 + 0.02)), "near the track's edge, just beyond the pad, is copper");
    assert!(!inside(Point::new(cx + 0.4 * r, cy - 0.3 * r)), "the arch is hollow all the way to the circle");
    // and the outer sides have their own (smaller) fillets: at the pad's corner they end flush
    let xs = at_pad.iter().flat_map(|p| p.outline.iter()).map(|q| q.x);
    let (lo, hi) = xs.fold((f64::MAX, f64::MIN), |(l, h), x| (l.min(x), h.max(x)));
    assert!(lo >= 5.0 - 0.5125 - 1e-6 && hi <= 5.0 + 0.5125 + 1e-6, "{lo} {hi}");
}

#[test]
fn a_thin_track_ending_at_the_edge_of_a_wide_one_gets_the_notches_filled_like_any_t() {
    let mut b = Board::new("t", 40.0, 30.0);
    // a wide track (0.5) in one piece, and a thin one (0.25) that comes in at 45 degrees and ends in its copper, off its
    // centre line (0.25 from it, at its edge): the two touch, but there is no joint at the end of the thin one
    b.tracks.push(trk((5.0, 10.0), (25.0, 10.0), 0.5));
    b.tracks.push(trk((4.0, 14.0), (8.0, 14.0), 0.25));
    b.tracks.push(trk((8.0, 14.0), (11.75, 10.25), 0.25));
    let f = finished(&b).unwrap();
    // a fillet in the notch on each side of the branch: one polygon each, near the joint (at about x = 11.5 .. 12)
    let near: Vec<&Patch> = f.patches.iter().filter(|p| p.outline.iter().any(|q| (q.x - 11.75).abs() < 1.0 && (q.y - 10.0).abs() < 1.0)).collect();
    assert_eq!(near.len(), 2, "{} patches in all", f.patches.len());
    // the wide track is as it was (the corner of the branch elsewhere is rounded, which is another matter)
    assert!(f.board.tracks.iter().any(|t| t.a == Point::new(5.0, 10.0) && t.b == Point::new(25.0, 10.0) && t.width == 0.5));
    // and every piece of the fillets keeps within the copper of the two tracks' union or the notch: nothing is put on the
    // other side of the wide track
    assert!(near.iter().all(|p| p.outline.iter().all(|q| q.y >= 10.0 - 0.25 - 0.05)), "nothing below the wide track's edge");
    assert!(drc::check_final(&b).is_empty(), "{:?}", drc::check_final(&b));
}

#[test]
fn a_branch_that_does_not_touch_the_other_track_gets_no_fillet() {
    let mut b = Board::new("t", 40.0, 30.0);
    b.tracks.push(trk((5.0, 10.0), (25.0, 10.0), 0.5));
    // 0.3 mm from the wide track's edge: a gap, not a joint
    b.tracks.push(trk((8.0, 14.0), (11.45, 10.55), 0.25));
    let f = finished(&b).unwrap();
    assert!(f.patches.is_empty(), "{} patches", f.patches.len());
}

#[test]
fn a_baked_width_change_goes_in_steps_too_fine_to_show() {
    let mut b = Board::new("t", 40.0, 30.0);
    pad(&mut b, 5.0, 5.0, "A");
    pad(&mut b, 25.0, 5.0, "A");
    b.tracks.push(trk((5.0, 5.0), (15.0, 5.0), 0.5));
    b.tracks.push(trk((15.0, 5.0), (25.0, 5.0), 0.25));
    smooth_tracks(&mut b, &SmoothOptions { corners: false, ..Default::default() });
    let mut widths: Vec<f64> = b.tracks.iter().map(|t| t.width).collect();
    widths.sort_by(|a, b| a.partial_cmp(b).unwrap());
    widths.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
    // from 0.25 to 0.5 in steps of 0.02 mm at most
    let biggest = widths.windows(2).map(|w| w[1] - w[0]).fold(0.0f64, f64::max);
    assert!(biggest <= 0.02 + 1e-9, "{widths:?}");
    assert!(ratsnest(&b).is_empty() && drc::check(&b).is_empty());
}

/// A wide track ending on a pad that is narrower than it would stick out of the pad with its round end: it gets a neck as wide as the pad.
#[test]
fn a_wide_track_on_a_narrow_pad_gets_a_neck_as_wide_as_the_pad() {
    let mut b = Board::new("t", 40.0, 30.0);
    // a QFN-like pad, 0.3 wide and 0.85 tall, and a 0.6 mm track coming in from the lower right
    let mut p = Pad::new(Point::new(10.0, 10.0), PadShape::Rect { w: 0.3, h: 0.85 }, None, Side::Top);
    p.net = "VS".into();
    b.pads.push(p);
    let mut far = Pad::new(Point::new(20.0, 3.0), PadShape::Rect { w: 1.5, h: 1.5 }, None, Side::Top);
    far.net = "VS".into();
    b.pads.push(far);
    b.tracks.push(trk((10.0, 10.0), (14.0, 6.0), 0.6));
    b.tracks.push(trk((14.0, 6.0), (20.0, 3.0), 0.6));
    let f = finished(&b).expect("the finish is on");
    let at_pad = |t: &Track| t.a.dist(Point::new(10.0, 10.0)) < 1e-9 || t.b.dist(Point::new(10.0, 10.0)) < 1e-9;
    let first: Vec<&Track> = f.board.tracks.iter().filter(|t| at_pad(t)).collect();
    assert_eq!(first.len(), 1, "one piece starts at the pad");
    assert!((first[0].width - 0.3).abs() < 1e-9, "the neck is as wide as the pad: {:?}", first[0]);
    // no copper on the pad's end is wider than the pad within the neck's length
    let near_pad = f.board.tracks.iter().filter(|t| t.a.dist(Point::new(10.0, 10.0)) < 0.34).all(|t| t.width <= 0.3 + 1e-9);
    assert!(near_pad);
    // away from the pad the track keeps its width
    assert!(f.board.tracks.iter().any(|t| (t.width - 0.6).abs() < 1e-9));
    assert!(ratsnest(&f.board).is_empty(), "still connected");
    assert!(drc::check(&f.board).is_empty(), "{:?}", drc::check(&f.board));
    // the widening is one polygon, not a run of short tracks that step up (the shown shape has no stairs)
    assert!(!f.patches.is_empty(), "no polygon for the widening");
    let mut widths: Vec<f64> = f.board.tracks.iter().map(|t| t.width).collect();
    widths.sort_by(|a, b| a.partial_cmp(b).unwrap());
    widths.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
    assert_eq!(widths.len(), 2, "{widths:?}");
    // a pad as wide as the track needs no neck
    let mut wide = Board::new("t", 40.0, 30.0);
    let mut p2 = Pad::new(Point::new(10.0, 10.0), PadShape::Rect { w: 1.0, h: 1.0 }, None, Side::Top);
    p2.net = "A".into();
    wide.pads.push(p2);
    let mut q2 = Pad::new(Point::new(20.0, 3.0), PadShape::Rect { w: 1.5, h: 1.5 }, None, Side::Top);
    q2.net = "A".into();
    wide.pads.push(q2);
    wide.tracks.push(trk((10.0, 10.0), (20.0, 3.0), 0.6));
    let g = finished(&wide).unwrap();
    assert!(g.board.tracks.iter().all(|t| t.width >= 0.6 - 1e-9 || t.width < 0.0), "{:?}", g.board.tracks.iter().map(|t| t.width).collect::<Vec<_>>());
}

/// From the side (straight into a face of the pad, across its 0.3 mm width): the pad is tall enough for the track, so the track is not
/// narrowed: it is shortened until the tip of its round end just touches the far face of the pad, which cuts what stuck out.
#[test]
fn a_wide_track_entering_a_narrow_pad_from_the_side_is_cut_at_the_far_face_of_the_pad() {
    for (end, label) in [((10.0, 10.0), "ending at the centre"), ((9.9, 10.0), "ending off the centre")] {
        let mut b = Board::new("t", 40.0, 30.0);
        let mut p = Pad::new(Point::new(10.0, 10.0), PadShape::Rect { w: 0.3, h: 0.85 }, None, Side::Top);
        p.net = "VS".into();
        b.pads.push(p);
        let mut far = Pad::new(Point::new(20.0, 10.0), PadShape::Rect { w: 1.5, h: 1.5 }, None, Side::Top);
        far.net = "VS".into();
        b.pads.push(far);
        // a 0.6 mm track from the right, across the 0.3 mm width of the pad, with only a short first piece
        b.tracks.push(trk(end, (10.7, 10.0), 0.6));
        b.tracks.push(trk((10.7, 10.0), (20.0, 10.0), 0.6));
        let f = finished(&b).unwrap();
        // no copper of the track lies to the left of the pad's far face (x = 9.85)
        let leftmost = f.board.tracks.iter().map(|t| t.a.x.min(t.b.x) - t.width / 2.0).fold(f64::MAX, f64::min);
        assert!(leftmost >= 9.85 - 1e-6, "{label}: the round end reaches x = {leftmost:.3}, past the pad's far face at 9.85");
        // and it still reaches the pad (its tip is on the far face), at full width
        assert!(leftmost <= 9.85 + 1e-6, "{label}: the track is not cut back more than needed: {leftmost:.3}");
        assert!(f.board.tracks.iter().all(|t| (t.width - 0.6).abs() < 1e-9), "{label}: the width is not changed");
        // the fillets (the teardrop curves) at the face where the track meets the pad are kept
        assert!(!f.patches.is_empty(), "{label}: the teardrop at the pad is still there");
        assert!(drc::check(&f.board).is_empty(), "{label}: {:?}", drc::check(&f.board));
        assert!(ratsnest(&f.board).is_empty(), "{label}: still connected to the pad");
    }
}


#[test]
fn a_class_can_round_its_corners_with_its_own_radius_and_the_others_keep_the_boards() {
    let mut b = l_shape(); // net A
    pad(&mut b, 5.0, 25.0, "B");
    pad(&mut b, 20.0, 28.0, "B");
    b.tracks.push(trk((5.0, 25.0), (20.0, 25.0), 0.25));
    b.tracks.push(trk((20.0, 25.0), (20.0, 28.0), 0.25));
    b.finish = Finish { corners: false, tapers: false, forks: false, ..Default::default() };
    assert!(finished(&b).is_none(), "nothing is on");
    b.net_classes.push(NetClass { name: "B".into(), nets: vec!["B".into()], finish: FinishOverride { corners: Some(true), radius: Some(1.0), ..Default::default() }, ..Default::default() });
    let f = finished(&b).expect("the class turns the corners on");
    assert!(f.board.tracks.len() > b.tracks.len());
    // net A's corner at (25, 5) is still sharp
    assert!(f.board.tracks.iter().any(|t| t.a == Point::new(25.0, 5.0) || t.b == Point::new(25.0, 5.0)));
}

#[test]
fn old_files_with_excluded_nets_get_a_class_that_turns_the_finish_off() {
    let mut b = l_shape();
    b.finish_exclude = vec!["A".into()];
    b.migrate_finish_exclude();
    assert!(b.finish_exclude.is_empty());
    assert_eq!(b.class_of("A").unwrap().finish, FinishOverride::off());
    assert_eq!(b.class_of("A").unwrap().track_width, 0.25);
}

/// A wide track coming straight into the face of a pad that is wider across than deep: the neck is as wide as the face (no step at the pad's
/// edge), and its round end does not reach past the far face.
#[test]
fn the_neck_is_as_wide_as_the_face_the_track_enters_by() {
    let mut b = Board::new("t", 40.0, 30.0);
    let mut p = Pad::new(Point::new(10.0, 10.0), PadShape::Rect { w: 0.9, h: 0.8 }, None, Side::Top);
    p.net = "A".into();
    b.pads.push(p);
    let mut far = Pad::new(Point::new(10.0, 25.0), PadShape::Rect { w: 3.0, h: 3.0 }, None, Side::Top);
    far.net = "A".into();
    b.pads.push(far);
    b.tracks.push(trk((10.0, 10.0), (10.0, 25.0), 1.2));
    let f = finished(&b).unwrap();
    let neck = f.board.tracks.iter().find(|t| t.a.x == 10.0 && t.a.y < 10.4 && t.width < 1.0).expect("a neck");
    assert!((neck.width - 0.9).abs() < 1e-9, "as wide as the face: {neck:?}");
    // the round end stays inside the pad's depth (0.8): its far point is no further than the pad's far face
    assert!(neck.a.y - neck.width / 2.0 >= 10.0 - 0.4 - 1e-9, "{neck:?}");
    assert!(ratsnest(&f.board).is_empty());
}

/// A stretch the class lets keep its own width is left out of the current check and the widening, and it follows the segment, not the track.
#[test]
fn a_width_exception_is_left_out_of_the_current_check() {
    use crate::current::{is_excepted, net_widths, widen_net, CopperSpec};
    let mut b = Board::new("t", 40.0, 30.0);
    pad(&mut b, 5.0, 5.0, "A");
    pad(&mut b, 25.0, 5.0, "A");
    b.tracks.push(trk((5.0, 5.0), (15.0, 5.0), 0.5));
    b.tracks.push(trk((15.0, 5.0), (25.0, 5.0), 0.1));
    b.net_currents.insert("A".into(), 3.0);
    let conn = drc::connectivity(&b);
    let before = net_widths(&b, &conn, &CopperSpec::default());
    assert_eq!(before[0].thinnest, Some(0.1));
    b.net_classes.push(crate::NetClass { name: "A".into(), nets: vec!["A".into()], width_exceptions: vec![crate::WidthException { net: "A".into(), a: Point::new(15.0, 5.0), b: Point::new(25.0, 5.0), width: 0.1 }], ..Default::default() });
    assert!(is_excepted(&b, "A", 1) && !is_excepted(&b, "A", 0));
    assert_eq!(net_widths(&b, &conn, &CopperSpec::default())[0].thinnest, Some(0.5));
    widen_net(&mut b, &conn, "A", 1.0);
    assert_eq!(b.tracks[1].width, 0.1, "the exception keeps its width");
    assert_eq!(b.tracks[0].width, 1.0);
    // the file keeps it
    let back: crate::NetClass = serde_json::from_str(&serde_json::to_string(&b.net_classes[0]).unwrap()).unwrap();
    assert_eq!(back.width_exceptions.len(), 1);
}

#[test]
fn a_pour_of_another_net_keeps_its_clearance_from_the_fillets_and_follows_their_curve() {
    let mut b = Board::new("t", 40.0, 30.0);
    let mut p = Pad::new(Point::new(10.0, 10.0), PadShape::RoundRect { w: 3.0, h: 3.0, r: 0.25 }, None, Side::Top);
    p.net = "A".into();
    b.pads.push(p);
    pad_sized(&mut b, 10.0, 22.0, "A", 1.0);
    b.tracks.push(trk((10.0, 10.0), (10.0, 22.0), 0.5));
    b.zones.push(Zone::new("GND", Side::Top, vec![Point::new(1.0, 1.0), Point::new(39.0, 1.0), Point::new(39.0, 29.0), Point::new(1.0, 29.0)]));
    // a pad of the pour's net, so that the pour is not an island
    pad_sized(&mut b, 30.0, 20.0, "GND", 1.0);
    let f = finished(&b).unwrap();
    assert!(!f.board.pour_cuts.is_empty(), "the fillets are handed to the pours");
    let c = f.board.zones[0].clearance;
    let conn = crate::drc::connectivity(&f.board);
    let fill = crate::zonefill::zone_fill(&f.board, &f.board.zones[0], &conn);
    // the distance from a point to the copper of the patches (0 inside one)
    let seg = |p: Point, a: Point, q: Point| {
        let (dx, dy) = (q.x - a.x, q.y - a.y);
        let t = (((p.x - a.x) * dx + (p.y - a.y) * dy) / (dx * dx + dy * dy).max(1e-18)).clamp(0.0, 1.0);
        p.dist(Point::new(a.x + dx * t, a.y + dy * t))
    };
    let to_patch = |p: Point| {
        f.patches.iter().map(|pt| if crate::geom::inside_polygon(&pt.outline, p) { 0.0 } else { (0..pt.outline.len()).map(|i| seg(p, pt.outline[i], pt.outline[(i + 1) % pt.outline.len()])).fold(f64::MAX, f64::min) }).fold(f64::MAX, f64::min)
    };
    let near = fill.iter().flat_map(|s| s.outer.iter().chain(s.holes.iter().flatten())).map(|&p| to_patch(p)).fold(f64::MAX, f64::min);
    // the pour's edge is a polygon round the grown curve: a few µm inside it at most
    assert!(near >= c - 0.01, "the pour comes {near} mm from a fillet (clearance {c})");
    // and it follows the fillet: somewhere the pour's edge is at the clearance from it, not only from the pad and the track
    assert!(near <= c + 0.01, "{near}");
    // cut round the pad and the track only, the pour's corner between them came too close to the fillet
    let mut bare = f.board.clone();
    bare.pour_cuts.clear();
    // (without the minimum width, whose opening rounds that corner away from the fillet)
    bare.rules.min_track_width = 0.0;
    let old = crate::zonefill::zone_fill(&bare, &bare.zones[0], &conn);
    let near_old = old.iter().flat_map(|s| s.outer.iter().chain(s.holes.iter().flatten())).map(|&p| to_patch(p)).fold(f64::MAX, f64::min);
    assert!(near_old < c - 0.02, "{near_old}");
}

/// A wide track that comes into the side of a tall, narrow pad from a through-hole pad, while a thin branch leaves the same point for
/// another pad: the round end of the wide track is still cut back to the far face of the pad (the branch does not stop it).
#[test]
fn a_wide_track_is_cut_at_the_far_face_even_when_a_thin_branch_leaves_the_same_point() {
    let mut b = Board::new("t", 40.0, 30.0);
    let mut tht = Pad::new(Point::new(5.0, 5.0), PadShape::Circle { d: 1.85 }, Some(1.0), Side::Top);
    tht.net = "A".into();
    b.pads.push(tht);
    // an inductor's pad, 0.8 wide (along the track) and 2.8 tall
    let mut l = Pad::new(Point::new(9.0, 5.77), PadShape::RoundRect { w: 0.8, h: 2.8, r: 0.25 }, None, Side::Top);
    l.net = "A".into();
    b.pads.push(l);
    let mut c = Pad::new(Point::new(9.0, 8.5), PadShape::RoundRect { w: 1.3, h: 0.6, r: 0.25 }, None, Side::Top);
    c.net = "A".into();
    b.pads.push(c);
    b.tracks.push(trk((5.0, 5.0), (5.77, 5.77), 1.7));
    b.tracks.push(trk((5.77, 5.77), (9.0, 5.77), 1.7));
    b.tracks.push(trk((9.0, 5.77), (9.0, 8.5), 0.25));
    let f = finished(&b).unwrap();
    // the pad's far face is at x = 9.4: no copper of the wide track reaches past it
    let right = f.board.tracks.iter().filter(|t| t.width > 1.0).map(|t| t.a.x.max(t.b.x) + t.width / 2.0).fold(f64::MIN, f64::max);
    assert!((right - 9.4).abs() < 1e-6, "the wide track's round end reaches x = {right:.3}");
    // the branch is kept where it was
    assert!(f.board.tracks.iter().any(|t| t.width < 0.3 && t.a == Point::new(9.0, 5.77)));
    assert!(ratsnest(&f.board).is_empty(), "still connected");
    assert!(drc::check(&f.board).is_empty(), "{:?}", drc::check(&f.board));
}

/// A track that starts on a round pad but not at its centre (drawn from the pad's edge, off its middle) still gets a teardrop: its sides
/// are the tangents to the pad's circle, and nothing of it lies outside the circle and the track's widening.
#[test]
fn a_track_that_starts_off_the_centre_of_a_round_pad_gets_a_teardrop() {
    for (start, label) in [((5.5, 5.2), "past the centre"), ((4.8, 4.75), "before the centre")] {
        let mut b = Board::new("t", 40.0, 30.0);
        let mut tht = Pad::new(Point::new(5.0, 5.0), PadShape::Circle { d: 2.0 }, Some(1.0), Side::Top);
        tht.net = "A".into();
        b.pads.push(tht);
        pad_sized(&mut b, 15.0, start.1, "A", 1.0);
        b.tracks.push(trk(start, (15.0, start.1), 0.25));
        let f = finished(&b).unwrap();
        let near: Vec<&Patch> = f.patches.iter().filter(|p| p.outline.iter().all(|q| q.x < 10.0)).collect();
        assert_eq!(near.len(), 1, "{label}: one teardrop at the round pad");
        let o = &near[0].outline;
        // nothing reaches further than the end of the widening: half the pad's diameter (1 mm) beyond the circle's edge at x = 6
        assert!(o.iter().all(|q| q.x <= 5.0 + 1.0 + 1.0 + 0.05), "{label}: {o:?}");
        // just outside the circle the teardrop is wider than the track (0.25): copper 0.2 from the track's line on both sides
        let x = 5.0 + 1.05;
        assert!(crate::geom::inside_polygon(o, Point::new(x, start.1 + 0.2)) && crate::geom::inside_polygon(o, Point::new(x, start.1 - 0.2)), "{label}: {o:?}");
        assert!(drc::check(&f.board).is_empty(), "{label}: {:?}", drc::check(&f.board));
    }
}

/// A track that ends on a pad near its edge, so that its round end would stick out of the pad: the end is made flat (the track is
/// shortened by the radius of its round end and a rectangle fills back to where it ended), so no copper is outside the pad beyond the
/// end and nothing is added.
#[test]
fn the_round_end_of_a_track_that_would_stick_out_of_its_pad_is_made_flat() {
    let mut b = Board::new("t", 40.0, 30.0);
    let mut p = Pad::new(Point::new(10.0, 5.0), PadShape::RoundRect { w: 1.0, h: 1.0, r: 0.25 }, None, Side::Top);
    p.net = "A".into();
    b.pads.push(p);
    pad_sized(&mut b, 15.0, 5.25, "A", 1.0);
    // 0.5 wide, 0.25 off the pad's middle: its side runs along the pad's edge (y = 5.5) and fits, but the round end at x = 10.3 reaches
    // past the pad's rounded corner (centre (10.25, 5.25), r 0.25): up to 0.3 from that centre
    b.tracks.push(trk((15.0, 5.25), (10.3, 5.25), 0.5));
    let f = finished(&b).unwrap();
    let t = f.board.tracks.iter().find(|t| (t.width - 0.5).abs() < 1e-9).unwrap();
    let left = t.a.x.min(t.b.x);
    assert!((left - (10.3 + 0.24)).abs() < 1e-6, "the track is shortened by the radius of its end less 0.01: {left}");
    let rect = f.patches.iter().find(|p| p.outline.iter().any(|q| (q.x - 10.3).abs() < 1e-6)).expect("the flat end");
    // as wide as the track, from where it ended
    assert!(rect.outline.iter().all(|q| q.x >= 10.3 - 1e-6 && (q.y - 5.25).abs() <= 0.25 + 1e-6), "{:?}", rect.outline);
    assert!(crate::geom::signed_area(&rect.outline) > 0.0, "counter-clockwise like the other patches");
    assert!(ratsnest(&f.board).is_empty() && drc::check_final(&b).is_empty());
    // a round end that lies within its pad is left round
    let mut c = Board::new("t", 40.0, 30.0);
    let mut q = Pad::new(Point::new(10.0, 5.0), PadShape::Rect { w: 1.5, h: 1.5 }, None, Side::Top);
    q.net = "A".into();
    c.pads.push(q);
    pad_sized(&mut c, 15.0, 5.0, "A", 1.0);
    c.tracks.push(trk((15.0, 5.0), (10.0, 5.0), 0.25));
    let g = finished(&c).unwrap();
    assert!(g.board.tracks.iter().any(|t| t.a == Point::new(10.0, 5.0) || t.b == Point::new(10.0, 5.0)));
}

/// The teardrop of a round pad reaches half its diameter beyond the edge, and 1 mm at most.
#[test]
fn the_teardrop_of_a_big_round_pad_ends_a_millimetre_from_its_edge() {
    for (d, tail) in [(1.6, 0.8), (2.0, 1.0), (5.0, 1.0)] {
        let mut b = Board::new("t", 40.0, 30.0);
        let mut p = Pad::new(Point::new(10.0, 10.0), PadShape::Circle { d }, None, Side::Top);
        p.net = "A".into();
        b.pads.push(p);
        b.tracks.push(trk((10.0, 10.0), (20.0, 10.0), 0.3));
        let f = finished(&b).unwrap();
        let end = f.patches[0].outline.iter().map(|q| q.x).fold(f64::MIN, f64::max) - 10.0 - d / 2.0;
        assert!((end - tail).abs() < 0.03, "{d}: {end}");
    }
}

/// A track that leaves a rectangular pad at a slant has a fillet on each side (it used to be a wedge out to the pad's corners). Close to
/// a corner the fillet runs into the side behind it, or ends on it: no thorn of the corner is left beside the track.
#[test]
fn fillets_at_a_slant_from_a_rectangular_pad_leave_no_thorn_at_its_corner() {
    for (to, w) in [((2.0, 2.0), 0.3), ((1.5, 2.1), 0.3), ((2.6, 1.3), 0.3), ((2.0, 2.0), 0.5), ((1.2, 2.8), 0.3)] {
        for round in [0.0, 0.18] {
            let mut b = Board::new("t", 40.0, 30.0);
            let shape = if round > 0.0 { PadShape::RoundRect { w: 2.0, h: 1.4, r: round } } else { PadShape::Rect { w: 2.0, h: 1.4 } };
            let mut p = Pad::new(Point::new(10.0, 10.0), shape, None, Side::Top);
            p.net = "A".into();
            b.pads.push(p);
            b.tracks.push(trk((10.0, 10.0), (10.0 + to.0, 10.0 + to.1), w));
            let f = finished(&b).unwrap();
            assert_eq!(f.patches.len(), 1, "{to:?} {w} {round}");
            let o = &f.patches[0].outline;
            // small: near the pad, and no wider than two fillets
            assert!(o.iter().all(|q| shape.contains(q.x - 10.0, q.y - 10.0, -0.9)) && crate::geom::signed_area(o).abs() < 0.6, "{to:?} {w} {round} {o:?}");
            // no thorn: along the right edge of the track the copper goes from the pad to the track without a gap beside the corner
            let copper = |x: f64, y: f64| {
                let q = Point::new(10.0 + x, 10.0 + y);
                shape.contains(x, y, 0.0) || crate::geom::inside_polygon(o, q) || drc::point_seg(q, b.tracks[0].a, b.tracks[0].b) <= w / 2.0
            };
            if round == 0.0 && to != (1.2, 2.8) {
                let corner = Point::new(1.0, 0.7);
                // the free side of the corner: never less than a right angle and a half of copper round it
                let filled = (0..72).filter(|k| { let a = f64::from(*k) * std::f64::consts::TAU / 72.0; copper(corner.x + 0.03 * a.cos(), corner.y + 0.03 * a.sin()) }).count();
                assert!(filled >= 28, "{to:?} {w}: copper {filled} of 72 round the corner");
            }
            assert!(drc::check_final(&b).is_empty());
        }
    }
}

/// The round end of a track that stops on a pad is made flat wherever a finish of its net is on, not only the tapers: with only the
/// corners on, the end of a wide track on a small pad still does not stick out of it.
#[test]
fn a_round_end_on_a_pad_is_flattened_with_only_the_corners_on() {
    let mut b = Board::new("t", 40.0, 30.0);
    let mut p = Pad::new(Point::new(10.0, 10.0), PadShape::Rect { w: 1.0, h: 1.0 }, None, Side::Top);
    p.net = "A".into();
    b.pads.push(p);
    pad_sized(&mut b, 20.0, 10.0, "A", 1.5);
    // a 0.8 mm track ending 0.3 mm from the pad's left face: its round end (0.4) reaches 0.1 mm past it
    b.tracks.push(trk((9.8, 10.0), (20.0, 10.0), 0.8));
    b.finish = Finish { corners: true, tapers: false, forks: false, ..Default::default() };
    let f = finished(&b).unwrap();
    let leftmost = f.board.tracks.iter().map(|t| t.a.x.min(t.b.x) - t.width / 2.0).fold(f64::MAX, f64::min);
    assert!(leftmost >= 9.5 - 1e-6, "the round end reaches x = {leftmost:.3}, past the pad's left face at 9.5");
    assert!(ratsnest(&f.board).is_empty());
}

/// A track only a little wider than the room on its pad (0.5 mm onto a 0.42 mm pad, as on an SOIC's pins; or 0.25 mm 0.06 mm off the centre
/// of a 0.3 mm pad): its sides stuck out of the pad, as the neck was only made for a track 0.1 mm wider or more. It gets a neck as wide as
/// the room, and finishing again changes nothing.
#[test]
fn a_track_a_little_wider_than_its_pad_gets_a_neck() {
    for (pad_h, width, off, label) in [(0.42, 0.5, 0.0, "0.5 on 0.42"), (0.3, 0.25, 0.06, "0.25 off the centre of 0.3")] {
        let mut b = Board::new("t", 40.0, 30.0);
        let mut p = Pad::new(Point::new(10.0, 10.0), PadShape::Rect { w: 0.889, h: pad_h }, None, Side::Top);
        p.net = "A".into();
        b.pads.push(p);
        pad_sized(&mut b, 20.0, 10.0 + off, "A", 1.5);
        b.tracks.push(trk((10.0, 10.0 + off), (20.0, 10.0 + off), width));
        let f = finished(&b).unwrap();
        // no track copper lies above or below the pad where the track is on it (x from 9.56 to 10.44)
        for t in &f.board.tracks {
            if t.a.x.min(t.b.x) < 10.44 {
                let y = t.a.y;
                assert!(y + t.width / 2.0 <= 10.0 + pad_h / 2.0 + 1e-6 && y - t.width / 2.0 >= 10.0 - pad_h / 2.0 - 1e-6, "{label}: {t:?}");
            }
        }
        assert!(ratsnest(&f.board).is_empty(), "{label}");
        let again = finished(&f.board).map_or(f.board.tracks.len(), |g| g.board.tracks.len());
        assert_eq!(again, f.board.tracks.len(), "{label}: finishing twice is the same as once");
    }
}

/// A wide stub shorter than its round end (a 1.2 mm track 0.42 mm long onto a 0.9 x 0.8 pad, as from a switch's pad): it is shortened as far
/// as it goes, and what is left beyond the pad is far less than the round end was.
#[test]
fn a_stub_shorter_than_its_round_end_is_shortened_as_far_as_it_goes() {
    let mut b = Board::new("t", 40.0, 30.0);
    let mut p = Pad::new(Point::new(10.0, 10.0), PadShape::Rect { w: 0.9, h: 0.8 }, None, Side::Top);
    p.net = "A".into();
    b.pads.push(p);
    pad_sized(&mut b, 20.0, 10.0, "A", 3.0);
    b.tracks.push(trk((10.0, 10.0), (10.3, 10.3), 1.2));
    b.tracks.push(trk((10.3, 10.3), (20.0, 10.3), 1.2));
    let before = 10.0 - 0.6;
    let f = finished(&b).unwrap();
    let leftmost = f.board.tracks.iter().map(|t| t.a.x.min(t.b.x) - t.width / 2.0).fold(f64::MAX, f64::min);
    assert!(leftmost > before + 0.2, "the stub's end at the pad is pulled back: {leftmost:.3} (was {before:.3})");
    assert!(ratsnest(&f.board).is_empty());
    assert!(drc::check(&f.board).is_empty(), "{:?}", drc::check(&f.board));
}

/// Two routes into one pad side by side (as on a real board: one on the pad's centre line, one 0.06 mm to the side, both 0.25 mm onto a
/// 0.3 mm pad): the one to the side gets its neck, the other is not taken for a junction at its end.
#[test]
fn a_track_beside_another_into_the_same_pad_still_gets_its_neck() {
    let mut b = Board::new("t", 40.0, 30.0);
    let mut p = Pad::new(Point::new(24.74, 7.45), PadShape::Rect { w: 0.3, h: 0.65 }, None, Side::Top);
    p.net = "A".into();
    b.pads.push(p);
    pad_sized(&mut b, 24.74, 3.0, "A", 1.5);
    pad_sized(&mut b, 26.0, 3.0, "A", 1.5);
    b.tracks.push(trk((24.74, 3.0), (24.74, 7.25), 0.25));
    b.tracks.push(trk((24.8, 7.45), (24.8, 3.6), 0.25));
    b.tracks.push(trk((24.8, 3.6), (26.0, 3.0), 0.25));
    let f = finished(&b).unwrap();
    // on the pad (y above 7.125) no copper of the tracks reaches past the pad's right edge (x = 24.89)
    for t in f.board.tracks.iter().filter(|t| t.a.y.max(t.b.y) > 7.125) {
        assert!(t.a.x.max(t.b.x) + t.width / 2.0 <= 24.89 + 1e-6, "{t:?}");
    }
    assert!(ratsnest(&f.board).is_empty());
}

/// A route that stopped at (6.65, 17.25) on an inductor's pad (0.8 x 2.7 at (6.6, 16.5)) and was drawn on 0.07 mm slanting to (6.6, 17.3), all
/// 1.1 mm wide (a real board): the stub is dropped, and the track's end is cut back at the pad's far face like any other, so nothing sticks
/// out past the pad's left face (x = 6.2).
#[test]
fn a_tiny_stub_on_a_pad_does_not_keep_the_round_end_sticking_out() {
    let mut b = Board::new("t", 40.0, 30.0);
    let mut p = Pad::new(Point::new(6.6, 16.5), PadShape::RoundRect { w: 0.8, h: 2.7, r: 0.25 }, None, Side::Top);
    p.net = "A".into();
    b.pads.push(p);
    pad_sized(&mut b, 9.0, 17.25, "A", 1.1);
    b.tracks.push(trk((9.0, 17.25), (6.65, 17.25), 1.1));
    b.tracks.push(trk((6.65, 17.25), (6.6, 17.3), 1.1));
    let f = finished(&b).unwrap();
    let leftmost = f.board.tracks.iter().map(|t| t.a.x.min(t.b.x) - t.width / 2.0).fold(f64::MAX, f64::min);
    assert!(leftmost >= 6.2 - 1e-6, "the round end reaches x = {leftmost:.3}, past the pad's left face at 6.2");
    let patch_left = f.patches.iter().flat_map(|p| p.outline.iter()).map(|q| q.x).fold(f64::MAX, f64::min);
    assert!(patch_left >= 6.2 - 1e-6, "a patch reaches x = {patch_left:.3}");
    assert!(ratsnest(&f.board).is_empty());
    // a stub with a free end that is not on a pad, or that joins a track ending off the pad, is kept
    let mut c = b.clone();
    c.tracks[1] = trk((6.65, 17.25), (6.6, 17.9), 1.1);
    assert_eq!(finished(&c).unwrap().board.tracks.iter().filter(|t| t.a == Point::new(6.6, 17.9) || t.b == Point::new(6.6, 17.9)).count(), 1);
}

/// Draws the teardrops of round pads and of slanted ways out: as they are, and with the circle's worked out from the outline too, one
/// above the other (a PGM picture): `TEARDROPS=out.pgm cargo test -p pcb-core --lib teardrops_before_and_after -- --ignored`.
#[test]
#[ignore = "writes a picture; sets a switch the other tests see"]
fn teardrops_before_and_after() {
    use crate::gerber_view::{parse_gerber, rasterize, Frame};
    let Ok(out) = std::env::var("TEARDROPS") else { return };
    let mut b = Board::new("t", 44.0, 8.0);
    let shapes = [
        (PadShape::Circle { d: 1.6 }, (0.0, 3.0), 0.3),
        (PadShape::Circle { d: 1.6 }, (0.0, 3.0), 0.8),
        (PadShape::Oval { w: 1.6, h: 2.6 }, (0.0, 3.0), 0.3),
        (PadShape::Oval { w: 2.6, h: 1.6 }, (2.0, 2.0), 0.3),
        (PadShape::Rect { w: 2.0, h: 1.4 }, (2.0, 2.0), 0.3),
        (PadShape::RoundRect { w: 2.0, h: 1.4, r: 0.18 }, (2.0, 2.0), 0.5),
        (PadShape::Rect { w: 2.0, h: 1.4 }, (1.2, 2.8), 0.3),
        (PadShape::Rect { w: 2.0, h: 1.4 }, (1.5, 2.1), 0.3),
        (PadShape::Rect { w: 2.0, h: 1.4 }, (2.6, 1.3), 0.3),
    ];
    for (k, (shape, to, w)) in shapes.into_iter().enumerate() {
        let at = Point::new(2.5 + 4.6 * k as f64, 2.5);
        let mut p = Pad::new(at, shape, None, Side::Top);
        p.net = format!("N{k}");
        b.pads.push(p);
        b.tracks.push(Track { side: Side::Top, a: at, b: Point::new(at.x + to.0, at.y + to.1), width: w });
    }
    let f = Frame { x0: 0.0, y1: 7.0, px: 50.0, w: 2160, h: 350 };
    let mut picture = vec![];
    for every in [false, true] {
        crate::smooth::EVERY_SHAPE.store(every, std::sync::atomic::Ordering::Relaxed);
        picture.extend(rasterize(&parse_gerber(&gerber::copper(&b, Side::Top)).unwrap(), &f));
    }
    crate::smooth::EVERY_SHAPE.store(false, std::sync::atomic::Ordering::Relaxed);
    let mut file = format!("P5 {} {} 255\n", f.w, 2 * f.h).into_bytes();
    file.extend(picture);
    std::fs::write(out, file).unwrap();
}
