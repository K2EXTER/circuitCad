use crate::autoroute::*;
use crate::*;

fn pad(b: &mut Board, x: f64, y: f64, net: &str) {
    let mut p = Pad::new(Point::new(x, y), PadShape::Rect { w: 1.0, h: 1.0 }, None, Side::Top);
    p.net = net.into();
    b.pads.push(p);
}

fn class(name: &str, nets: &[&str], width: f64, clearance: f64) -> NetClass {
    NetClass { name: name.into(), nets: nets.iter().map(|n| n.to_string()).collect(), track_width: width, clearance, ..Default::default() }
}

/// The first class that lists a net is the one that counts; a net in no class has none.
#[test]
fn a_net_is_looked_up_in_the_classes() {
    let mut b = Board::new("t", 30.0, 20.0);
    b.net_classes.push(class("電源", &["VIN", "GND"], 0.6, 0.3));
    b.net_classes.push(class("別", &["VIN", "SIG"], 0.2, 0.2));
    assert_eq!(b.class_of("VIN").unwrap().name, "電源");
    assert_eq!(b.class_of("SIG").unwrap().name, "別");
    assert!(b.class_of("X").is_none() && b.class_of("").is_none());
    // the clearance between two nets is the board's rule, or the more of what either class asks for
    assert_eq!(b.clearance_between(Some("X"), Some("Y")), b.rules.min_clearance);
    assert_eq!(b.clearance_between(Some("X"), Some("VIN")), 0.3);
    assert_eq!(b.clearance_between(Some("SIG"), Some("VIN")), 0.3);
    assert_eq!(b.max_clearance(), 0.3);
}

/// An old board file has no classes and still loads; a board with none writes no `net_classes`.
#[test]
fn boards_without_classes_load_and_save_as_before() {
    let b = Board::new("t", 30.0, 20.0);
    let json = serde_json::to_string(&b).unwrap();
    assert!(!json.contains("net_classes"), "nothing is written for an empty list");
    let back: Board = serde_json::from_str(&json).unwrap();
    assert!(back.net_classes.is_empty());
    let mut c = b.clone();
    c.net_classes.push(class("電源", &["VIN"], 0.6, 0.3));
    let back: Board = serde_json::from_str(&serde_json::to_string(&c).unwrap()).unwrap();
    assert_eq!(back.net_classes, c.net_classes);
}

/// The DRC asks for the clearance of the class: two tracks 0.2 mm apart are fine for the board, too close for a class that wants 0.3 mm.
#[test]
fn the_drc_keeps_the_clearance_of_a_net_class() {
    let mut b = Board::new("t", 30.0, 20.0);
    pad(&mut b, 6.0, 10.0, "VIN");
    pad(&mut b, 24.0, 10.45, "SIG");
    b.tracks.push(Track { side: Side::Top, a: Point::new(6.0, 10.0), b: Point::new(20.0, 10.0), width: 0.25 });
    // 0.45 mm centre to centre: a gap of 0.2 mm, between VIN and a track that ends on the pad of SIG
    b.tracks.push(Track { side: Side::Top, a: Point::new(10.0, 10.45), b: Point::new(24.0, 10.45), width: 0.25 });
    let plain = drc::clearance(&b).len();
    b.net_classes.push(class("電源", &["VIN"], 0.25, 0.3));
    let classed = drc::clearance(&b);
    assert!(classed.len() > plain, "{plain} -> {}", classed.len());
    assert!(classed.iter().any(|v| v.message.contains("ネットクラス")), "{:?}", classed);
}

/// A net of a class is routed with the width of the class, and the others with the width asked for.
#[test]
fn a_classed_net_is_routed_with_its_class_width() {
    let mut b = Board::new("t", 40.0, 20.0);
    pad(&mut b, 5.0, 5.0, "VIN");
    pad(&mut b, 35.0, 5.0, "VIN");
    pad(&mut b, 5.0, 15.0, "SIG");
    pad(&mut b, 35.0, 15.0, "SIG");
    b.net_classes.push(class("電源", &["VIN"], 0.6, 0.3));
    let r = autoroute_sized(&mut b, &RouteOptions { grid: 0.25, ..Default::default() }, None);
    assert!(r.failed.is_empty(), "{:?}", r.failed);
    let conn = drc::connectivity(&b);
    let widths = |net: &str| b.tracks.iter().enumerate().filter(|(i, _)| conn.track_net(*i) == Some(net)).map(|(_, t)| t.width).collect::<Vec<_>>();
    assert!(!widths("VIN").is_empty() && widths("VIN").iter().all(|w| (*w - 0.6).abs() < 1e-9), "{:?}", widths("VIN"));
    assert!(widths("SIG").iter().all(|w| (*w - 0.25).abs() < 1e-9), "{:?}", widths("SIG"));
    assert!(drc::check(&b).is_empty(), "{:?}", drc::check(&b));
}

/// The clearance of a class is kept by the router: a track next to a classed net stays that far from it.
#[test]
fn the_router_keeps_the_clearance_of_a_net_class() {
    let mut b = Board::new("t", 40.0, 20.0);
    pad(&mut b, 5.0, 10.0, "SIG");
    pad(&mut b, 35.0, 10.0, "SIG");
    // a long wall of VIN copper that the signal has to go around, with a clearance of 1 mm asked for
    b.tracks.push(Track { side: Side::Top, a: Point::new(20.0, 0.8), b: Point::new(20.0, 19.2), width: 0.4 });
    b.tracks.push(Track { side: Side::Bottom, a: Point::new(20.0, 0.8), b: Point::new(20.0, 19.2), width: 0.4 });
    pad(&mut b, 20.0, 0.8, "VIN");
    b.net_classes.push(class("電源", &["VIN"], 0.4, 1.0));
    let _ = autoroute_sized(&mut b, &RouteOptions { grid: 0.25, ..Default::default() }, None);
    // whatever was found (or not), the DRC with the class clearance finds nothing wrong
    assert!(drc::clearance(&b).is_empty(), "{:?}", drc::clearance(&b));
}

/// The table of pairs takes the place of what the classes ask for themselves, wider or narrower, in any order of the names.
#[test]
fn a_pair_of_classes_has_a_clearance_of_its_own() {
    let mut b = Board::new("t", 30.0, 20.0);
    b.net_classes = vec![class("高電圧", &["HV1", "HV2"], 0.6, 1.0), class("信号", &["SIG"], 0.25, 0.2)];
    b.set_class_gap("信号", "高電圧", Some(3.0));
    b.set_class_gap("高電圧", "高電圧", Some(0.4));
    let c = |p, q| b.clearance_between(Some(p), Some(q));
    assert_eq!((c("HV1", "SIG"), c("SIG", "HV2"), c("HV1", "HV2"), c("HV1", "X"), c("SIG", "X")), (3.0, 3.0, 0.4, 1.0, 0.2));
    assert_eq!((b.clearance_between(Some("HV1"), None), b.max_clearance()), (1.0, 3.0));
    let back: Board = serde_json::from_str(&serde_json::to_string(&b).unwrap()).unwrap();
    assert_eq!(back.class_gaps, b.class_gaps);
    // never below the board's rule; taken out again: the classes' own
    b.set_class_gap("高電圧", "信号", Some(0.01));
    assert_eq!((b.class_gaps.len(), b.clearance_between(Some("HV1"), Some("SIG"))), (2, b.rules.min_clearance));
    b.set_class_gap("高電圧", "信号", None);
    assert_eq!(b.clearance_between(Some("HV1"), Some("SIG")), 1.0);
}

/// The smallest distance between the tracks of two nets.
fn tracks_apart(b: &Board, p: &str, q: &str) -> f64 {
    let conn = drc::connectivity(b);
    let of = |n: &str| b.tracks.iter().enumerate().filter(|(i, _)| conn.track_net(*i) == Some(n)).map(|(_, t)| t.clone()).collect::<Vec<_>>();
    let (x, y) = (of(p), of(q));
    x.iter().flat_map(|s| y.iter().filter(|t| t.side == s.side).map(|t| drc::seg_seg(s.a, s.b, t.a, t.b) - (s.width + t.width) / 2.0).collect::<Vec<_>>()).fold(f64::MAX, f64::min)
}

/// The router, by both of its ways, and the DRC go by the table: three lines that would run 1.5 mm apart, the signal kept 3 mm from
/// the high voltage, whose two nets may be close to each other though their class asks for 1 mm.
#[test]
fn the_router_and_the_drc_keep_to_the_table_of_pairs() {
    for negotiate in [false, true] {
        let mut b = Board::new("t", 40.0, 24.0);
        for (net, y) in [("HV1", 7.0), ("HV2", 8.7), ("SIG", 14.0)] {
            pad(&mut b, 4.0, y, net);
            pad(&mut b, 36.0, y, net);
        }
        // a wall without a net in the way of SIG: the short way round it is the one by the high voltage
        for side in [Side::Top, Side::Bottom] {
            b.tracks.push(Track { side, a: Point::new(20.0, 12.6), b: Point::new(20.0, 20.0), width: 0.4 });
        }
        b.net_classes = vec![class("高電圧", &["HV1", "HV2"], 0.3, 1.0), class("信号", &["SIG"], 0.25, 0.2)];
        b.set_class_gap("高電圧", "信号", Some(3.0));
        b.set_class_gap("高電圧", "高電圧", Some(0.4));
        let r = autoroute_sized(&mut b, &RouteOptions { grid: 0.25, negotiate, ..Default::default() }, None);
        assert!(r.failed.is_empty(), "{:?}", r.failed);
        assert!(drc::clearance(&b).is_empty(), "{:?}", drc::clearance(&b));
        assert!(tracks_apart(&b, "HV1", "SIG").min(tracks_apart(&b, "HV2", "SIG")) >= 3.0 - 1e-6);
        // the same board without the table's pair is not what the router would be stopped by
        b.tracks.push(Track { side: Side::Top, a: Point::new(4.0, 14.0), b: Point::new(4.0, 11.0), width: 0.25 });
        let v = drc::clearance(&b);
        assert!(v.iter().any(|v| v.message.contains("「高電圧」") && v.message.contains("「信号」") && v.message.contains("3.000")), "{v:?}");
    }
}

/// A pour keeps the clearance of the classes too (it used to keep only its own).
#[test]
fn a_pour_keeps_what_the_classes_ask_for() {
    let mut b = Board::new("t", 30.0, 20.0);
    pad(&mut b, 8.0, 10.0, "HV1");
    pad(&mut b, 22.0, 10.0, "SIG");
    pad(&mut b, 15.0, 3.0, "GND");
    b.tracks.push(Track { side: Side::Top, a: Point::new(8.0, 10.0), b: Point::new(8.0, 16.0), width: 0.4 });
    b.zones.push(Zone::new("GND", Side::Top, vec![Point::new(1.0, 1.0), Point::new(29.0, 1.0), Point::new(29.0, 19.0), Point::new(1.0, 19.0)]));
    let off = |b: &Board, pad: usize| {
        let conn = drc::connectivity(b);
        let p = &b.pads[pad];
        let side = |r: &[Point]| (0..r.len()).map(|i| (r[i], r[(i + 1) % r.len()])).collect::<Vec<_>>();
        let corner = |x: f64, y: f64| Point::new(p.pos.x + x, p.pos.y + y);
        let of_pad = side(&[corner(-0.5, -0.5), corner(0.5, -0.5), corner(0.5, 0.5), corner(-0.5, 0.5)]);
        let rings = crate::zonefill::merged_fills(b, &conn).into_iter().flat_map(|f| f.2).flat_map(|f| std::iter::once(f.outer).chain(f.holes));
        rings.flat_map(|r| side(&r)).flat_map(|(a, b)| of_pad.iter().map(move |(c, d)| drc::seg_seg(a, b, *c, *d)).collect::<Vec<_>>()).fold(f64::MAX, f64::min)
    };
    let (plain, key) = (off(&b, 0), crate::zonefill::geometry_key(&b));
    assert!((plain - b.zones[0].clearance).abs() < 0.02, "{plain}");
    b.net_classes = vec![class("高電圧", &["HV1"], 0.4, 1.0), class("グランド", &["GND"], 0.4, 0.2)];
    assert!((off(&b, 0) - 1.0).abs() < 0.02 && (off(&b, 1) - plain).abs() < 0.02, "{} {}", off(&b, 0), off(&b, 1));
    b.set_class_gap("高電圧", "グランド", Some(2.5));
    assert!((off(&b, 0) - 2.5).abs() < 0.02, "{}", off(&b, 0));
    assert_ne!(key, crate::zonefill::geometry_key(&b));
}

/// Copper of another net in the mask opening of a pad is said, and copper the opening reaches when the mask sits a little off; the
/// pad's own net and a board at the usual clearance have nothing.
#[test]
fn copper_in_the_mask_opening_of_a_pad_is_found() {
    let board = |gap: f64, net: &str, open: f64| {
        let mut b = Board::new("t", 30.0, 20.0);
        b.rules.mask_expansion = open;
        pad(&mut b, 10.0, 10.0, "A");
        pad(&mut b, 24.0, 10.5 + gap + 0.1, net);
        b.tracks.push(Track { side: Side::Top, a: Point::new(5.0, 10.5 + gap + 0.1), b: Point::new(24.0, 10.5 + gap + 0.1), width: 0.2 });
        b
    };
    let find = |b: &Board| drc::mask_window_checks(b).into_iter().map(|v| v.message).collect::<Vec<_>>();
    let m = find(&board(0.15, "B", 0.2));
    assert!(m.len() == 1 && m[0].contains("配線 (B)") && m[0].contains("短絡します"), "{m:?}");
    let m = find(&board(0.15, "B", 0.12));
    assert!(m.len() == 1 && m[0].contains("すぐ外"), "{m:?}");
    assert!(find(&board(0.15, "B", 0.05)).is_empty() && find(&board(0.15, "A", 0.2)).is_empty());
    // on the other face, a pour and a via
    let mut b = board(3.0, "B", 0.35);
    b.tracks[0].side = Side::Bottom;
    assert!(find(&b).is_empty());
    b.vias.push(Via { net: "B".into(), pos: Point::new(10.0, 9.0), diameter: 0.6, drill: 0.3 });
    let m = find(&b);
    assert!(m.len() == 1 && m[0].contains("ビア (B)"), "{m:?}");
    b.vias.clear();
    b.zones.push(Zone::new("B", Side::Top, vec![Point::new(1.0, 1.0), Point::new(29.0, 1.0), Point::new(29.0, 19.0), Point::new(1.0, 19.0)]));
    let m = find(&b);
    assert!(m.len() == 1 && m[0].contains("ベタ (B)"), "{m:?}");
    b.rules.mask_expansion = 0.05;
    assert!(find(&b).is_empty());
}

fn part_pad(b: &mut Board, refdes: &str, x: f64, y: f64, net: &str) {
    let mut p = Pad::new(Point::new(x, y), PadShape::Rect { w: 1.0, h: 1.0 }, None, Side::Top);
    p.net = net.into();
    p.refdes = refdes.into();
    p.pin = "1".into();
    b.pads.push(p);
}

/// A width for the wire between two parts: that connection is made first, with that width, even where the shortest tree would not
/// have it (C stands next to A, so the tree would join B to C); the rest of the net joins the two with the default width.
#[test]
fn the_wire_between_two_parts_has_the_width_given_for_it() {
    let mut b = Board::new("t", 40.0, 20.0);
    part_pad(&mut b, "A", 5.0, 10.0, "N");
    part_pad(&mut b, "B", 30.0, 10.0, "N");
    part_pad(&mut b, "C", 7.5, 13.0, "N");
    b.link_widths.push(LinkWidth { net: "N".into(), a: "A".into(), b: "B".into(), width: 0.6 });
    let r = autoroute_sized(&mut b, &RouteOptions { pad_lead: None, ..Default::default() }, None);
    assert!(r.failed.is_empty(), "{:?}", r.failed);
    let touching = |p: Point| b.tracks.iter().filter(move |t| t.a.dist(p) < 0.01 || t.b.dist(p) < 0.01).map(|t| t.width).collect::<Vec<_>>();
    let at_b = touching(Point::new(30.0, 10.0));
    assert!(!at_b.is_empty() && at_b.iter().all(|w| (*w - 0.6).abs() < 1e-9), "B: {at_b:?}");
    let at_c = touching(Point::new(7.5, 13.0));
    assert!(!at_c.is_empty() && at_c.iter().all(|w| (*w - 0.25).abs() < 1e-9), "C: {at_c:?}");
}

/// A link that names a part without a pad on the net is passed over, and one for a pair that is joined already makes no second wire.
#[test]
fn a_link_that_matches_nothing_does_nothing() {
    let mut b = Board::new("t", 40.0, 20.0);
    part_pad(&mut b, "A", 5.0, 10.0, "N");
    part_pad(&mut b, "B", 30.0, 10.0, "N");
    b.link_widths.push(LinkWidth { net: "N".into(), a: "A".into(), b: "Z".into(), width: 0.6 });
    let r = autoroute_sized(&mut b, &RouteOptions { pad_lead: None, ..Default::default() }, None);
    assert!(r.failed.is_empty());
    assert!(b.tracks.iter().all(|t| (t.width - 0.25).abs() < 1e-9));
    let n = b.tracks.len();
    b.link_widths = vec![LinkWidth { net: "N".into(), a: "A".into(), b: "B".into(), width: 0.6 }];
    let _ = autoroute_sized(&mut b, &RouteOptions { pad_lead: None, ..Default::default() }, None);
    assert_eq!(b.tracks.len(), n, "A and B are joined: nothing more is drawn");
}

/// The table's links reach the board: a link between two parts that have pads on the net, and not one for a part that is not there.
#[test]
fn the_table_of_requirements_gives_the_board_its_link_widths() {
    let mut b = Board::new("t", 40.0, 20.0);
    part_pad(&mut b, "A", 5.0, 10.0, "N");
    part_pad(&mut b, "B", 30.0, 10.0, "N");
    let spec = design_spec::DesignSpec {
        net_rules: vec![design_spec::NetRule {
            name: "n".into(),
            nets: vec!["N".into()],
            links: vec![design_spec::LinkWidth { a: "A".into(), b: "B".into(), width: 0.5 }, design_spec::LinkWidth { a: "A".into(), b: "Q".into(), width: 0.5 }],
            ..Default::default()
        }],
        ..Default::default()
    };
    let r = requirements::import_requirements(&mut b, &spec);
    assert_eq!(r.links, 1);
    assert_eq!(b.link_widths, vec![LinkWidth { net: "N".into(), a: "A".into(), b: "B".into(), width: 0.5 }]);
}

/// A width that does not fit (a wire wider than the board's edge allows) does not cost the connection: it is made with the net's own width.
#[test]
fn a_link_width_that_does_not_fit_falls_back_to_the_width_of_the_net() {
    let mut b = Board::new("t", 40.0, 20.0);
    part_pad(&mut b, "A", 5.0, 10.0, "N");
    part_pad(&mut b, "B", 30.0, 10.0, "N");
    b.link_widths.push(LinkWidth { net: "N".into(), a: "A".into(), b: "B".into(), width: 25.0 });
    let r = autoroute_sized(&mut b, &RouteOptions { pad_lead: None, ..Default::default() }, None);
    assert!(r.failed.is_empty(), "{:?}", r.failed);
    assert!(!b.tracks.is_empty() && b.tracks.iter().all(|t| (t.width - 0.25).abs() < 1e-9), "{:?}", b.tracks.iter().map(|t| t.width).collect::<Vec<_>>());
}
