use super::*;

fn p(x: f64, y: f64) -> Point {
    Point::new(x, y)
}

#[test]
fn route_modes_bend_as_documented() {
    let mut e = BoardEditor::default();
    // 45 degree: straight run first, then the diagonal
    assert_eq!(e.route_points(p(0.0, 0.0), p(10.0, 4.0)), vec![p(6.0, 0.0), p(10.0, 4.0)]);
    assert_eq!(e.route_points(p(0.0, 0.0), p(4.0, -10.0)), vec![p(0.0, -6.0), p(4.0, -10.0)]);
    e.bend_flip = true;
    assert_eq!(e.route_points(p(0.0, 0.0), p(10.0, 4.0)), vec![p(4.0, 4.0), p(10.0, 4.0)]);
    // exact diagonal and axis-aligned moves need no bend
    assert_eq!(e.route_points(p(0.0, 0.0), p(5.0, 5.0)), vec![p(5.0, 5.0)]);
    assert_eq!(e.route_points(p(0.0, 0.0), p(5.0, 0.0)), vec![p(5.0, 0.0)]);
    e.route_mode = RouteMode::Orthogonal;
    assert_eq!(e.route_points(p(0.0, 0.0), p(10.0, 4.0)), vec![p(0.0, 4.0), p(10.0, 4.0)]);
    e.bend_flip = false;
    assert_eq!(e.route_points(p(0.0, 0.0), p(10.0, 4.0)), vec![p(10.0, 0.0), p(10.0, 4.0)]);
    e.route_mode = RouteMode::Free;
    assert_eq!(e.route_points(p(0.0, 0.0), p(10.0, 4.0)), vec![p(10.0, 4.0)]);
}

#[test]
fn routing_clicks_create_connected_segments_and_undo_removes_them() {
    let mut e = BoardEditor::default();
    e.tool = Tool::Track;
    e.click(p(5.0, 5.0));
    e.click(p(15.0, 9.0)); // 45 degree route: two segments
    assert_eq!(e.board.tracks.len(), 2);
    let (t0, t1) = (&e.board.tracks[0], &e.board.tracks[1]);
    assert_eq!((t0.a, t1.b), (p(5.0, 5.0), p(15.0, 9.0)));
    assert_eq!(t0.b, t1.a);
    assert_eq!(e.pending, Some(p(15.0, 9.0)), "the route continues from the last point");
    e.click(p(15.0, 9.0)); // zero-length: nothing added
    assert_eq!(e.board.tracks.len(), 2);

    e.undo();
    assert_eq!(e.board.tracks.len(), 2, "the zero-length click made a checkpoint of the same state");
    e.undo();
    assert_eq!(e.board.tracks.len(), 0);
    e.redo();
    assert_eq!(e.board.tracks.len(), 2);
    // the first click of a route only picks the start, it is not an edit
    e.click(p(1.0, 1.0));
    assert!(!e.redo.is_empty());
    // a real edit clears the redo history
    e.click(p(3.0, 1.0));
    assert!(e.redo.is_empty());
}

#[test]
fn via_while_routing_switches_layer() {
    let mut e = BoardEditor::default();
    e.tool = Tool::Track;
    e.route_mode = RouteMode::Free;
    e.pending = Some(p(5.0, 5.0));
    e.route_via(p(5.0, 5.0), p(10.0, 5.0));
    assert_eq!((e.board.tracks.len(), e.board.vias.len()), (1, 1));
    assert_eq!(e.board.tracks[0].side, Side::Top);
    assert_eq!(e.side, Side::Bottom);
    assert_eq!(e.pending, Some(p(10.0, 5.0)));
    e.click(p(10.0, 12.0));
    assert_eq!(e.board.tracks[1].side, Side::Bottom);
    // top and bottom tracks are joined through the via
    let c = connectivity(&e.board);
    assert_eq!(c.track_group(0), c.track_group(1));
    assert_eq!(c.via_group(0), c.track_group(0));
}

#[test]
fn polygon_tools_need_three_points() {
    let mut e = BoardEditor::default();
    e.tool = Tool::OutlinePoly;
    e.click(p(0.0, 0.0));
    e.click(p(10.0, 0.0));
    e.finish_polygon();
    assert_eq!(e.board.outline.len(), 4, "unchanged: two points are not a polygon");
    assert!(e.status.contains("3点"));

    e.tool = Tool::OutlinePoly;
    set_poly(&mut e, &vec![p(0.0, 0.0), p(20.0, 0.0), p(20.0, 10.0), p(10.0, 10.0), p(10.0, 20.0), p(0.0, 20.0)]);
    e.finish_polygon();
    assert_eq!(e.board.outline.len(), 6, "an L-shaped board");
    e.undo();
    assert_eq!(e.board.outline.len(), 4);

    // zone: the duplicate last point from a double-click is dropped
    e.tool = Tool::Zone;
    e.zone_net = "GND".into();
    set_poly(&mut e, &vec![p(1.0, 1.0), p(9.0, 1.0), p(9.0, 9.0), p(9.0, 9.0)]);
    e.finish_polygon();
    assert_eq!(e.board.zones.len(), 1);
    assert_eq!(e.board.zones[0].outline().len(), 3);
    assert_eq!((e.board.zones[0].net.as_str(), e.board.zones[0].side), ("GND", Side::Top));
}

#[test]
fn a_shape_that_takes_away_is_a_child_of_the_pour_and_goes_with_undo() {
    let mut e = BoardEditor::default();
    e.tool = Tool::Zone;
    e.zone_net = "VNEG".into();
    set_poly(&mut e, &[p(0.0, 0.0), p(20.0, 0.0), p(20.0, 20.0), p(0.0, 20.0)]);
    e.finish_polygon();
    assert_eq!(e.selected, Some(Item::Zone(0)), "the new pour is selected, to go on drawing in it");
    // take away: no net to choose, and no new pour
    e.selected = None;
    e.zone_op = pcb_core::model::ShapeOp::Sub;
    set_poly(&mut e, &[p(5.0, 5.0), p(8.0, 5.0), p(8.0, 8.0), p(5.0, 8.0)]);
    e.finish_polygon();
    assert_eq!(e.board.zones.len(), 1, "a hole is not a new pour");
    assert_eq!(e.board.zones[0].holes().len(), 1);
    e.undo();
    assert!(e.board.zones[0].holes().is_empty(), "the hole goes with undo");
    // one net only: a pour of another net is left alone and the status says so
    e.hole_net = "GND".into();
    set_poly(&mut e, &[p(5.0, 5.0), p(8.0, 5.0), p(8.0, 8.0), p(5.0, 8.0)]);
    e.finish_polygon();
    assert!(e.board.zones[0].holes().is_empty() && e.status.contains("ありません"));
    // a polygon drawn with clicks closes by clicking the first point
    e.hole_net.clear();
    for q in [p(10.0, 10.0), p(12.0, 10.0), p(12.0, 12.0), p(10.0, 10.0)] {
        e.click(q);
    }
    assert_eq!(e.board.zones[0].holes().len(), 1);
}

#[test]
fn a_shape_drawn_with_a_pour_selected_is_added_to_that_pour_and_keeps_its_arcs() {
    let mut e = BoardEditor::default();
    e.tool = Tool::Zone;
    e.zone_net = "GND".into();
    set_poly(&mut e, &[p(0.0, 0.0), p(10.0, 0.0), p(10.0, 10.0), p(0.0, 10.0)]);
    e.finish_polygon();
    // a circle beside it, drawn while the pour is selected: a second shape of the same pour, two arcs
    e.poly_mode = PolyMode::Circle;
    e.click(p(14.0, 5.0));
    e.click(p(17.0, 5.0));
    assert_eq!(e.board.zones.len(), 1);
    let z = &e.board.zones[0];
    assert_eq!(z.shapes.len(), 2);
    assert_eq!((z.shapes[1].shape.verts.len(), z.shapes[1].op), (2, pcb_core::model::ShapeOp::Add));
    assert!(z.shapes[1].shape.verts.iter().all(|v| v.arc_mid.is_some()), "the circle is kept as arcs");
    assert_eq!(z.region().len(), 2, "the two shapes are apart: two pieces");
    // a shape drawn over the arc mode: the arc is kept as the point it passes through
    e.poly_mode = PolyMode::Lines;
    e.selected = None;
    e.click(p(30.0, 0.0));
    e.click(p(40.0, 0.0));
    e.poly_mode = PolyMode::ArcThrough;
    e.click(p(43.0, 5.0));
    e.click(p(40.0, 10.0));
    e.poly_mode = PolyMode::Lines;
    e.click(p(30.0, 10.0));
    e.click(p(30.0, 0.0));
    assert_eq!(e.board.zones.len(), 2, "no pour was selected: a pour of its own");
    let arcs = e.board.zones[1].shapes[0].shape.verts.iter().filter(|v| v.arc_mid.is_some()).count();
    assert_eq!(arcs, 1);
    // the bake button's work: the shapes become straight corners, the area stays
    let before = e.board.zones[1].region();
    assert!(pcb_core::zonefill::bake_zone(&mut e.board, 1));
    assert!(e.board.zones[1].shapes.iter().all(|zs| zs.shape.verts.iter().all(|v| v.arc_mid.is_none())));
    let after = e.board.zones[1].region();
    assert!((area(&before[0].outer) - area(&after[0].outer)).abs() < 0.5);
}

/// A polygon of straight lines as if its corners had been clicked (for the tests that finish it by hand).
fn set_poly(e: &mut BoardEditor, pts: &[Point]) {
    e.poly = pts.to_vec();
    e.poly_verts = pts.iter().map(|q| pcb_core::shape::Vertex::line(*q)).collect();
}

fn area(poly: &[Point]) -> f64 {
    poly.iter().zip(poly.iter().cycle().skip(1)).map(|(a, b)| a.x * b.y - b.x * a.y).sum::<f64>().abs() / 2.0
}

#[test]
fn a_shape_of_lines_and_an_arc_is_confirmed_as_a_pour() {
    let mut e = BoardEditor::default();
    e.tool = Tool::Zone;
    e.zone_net = "GND".into();
    // (0,0) -> (10,0) by lines, then an arc through (13,5) to (10,10), then a line to (0,10), closed on the first point
    e.click(p(0.0, 0.0));
    e.click(p(10.0, 0.0));
    e.poly_mode = PolyMode::ArcThrough;
    e.click(p(13.0, 5.0));
    assert_eq!(e.arc_mid, Some(p(13.0, 5.0)));
    e.click(p(10.0, 10.0));
    assert!(e.arc_mid.is_none() && e.poly.len() > 4, "the arc is many short pieces: {}", e.poly.len());
    e.poly_mode = PolyMode::Lines;
    e.click(p(0.0, 10.0));
    e.click(p(0.0, 0.0));
    assert_eq!(e.board.zones.len(), 1);
    let z = &e.board.zones[0];
    let outline = z.shapes[0].shape.flatten();
    assert!(area(&outline) > 100.0 + 5.0, "the arc bulges out of the 10 x 10 square: {}", area(&outline));
    assert!(outline.iter().any(|q| q.x > 11.0), "points of the arc");
    assert_eq!(z.shapes[0].shape.verts.iter().filter(|v| v.arc_mid == Some(p(13.0, 5.0))).count(), 1, "the arc keeps its middle point");
}

#[test]
fn a_tangent_arc_follows_the_last_line() {
    let mut e = BoardEditor::default();
    e.tool = Tool::Zone;
    e.zone_net = "GND".into();
    e.poly_mode = PolyMode::ArcTangent;
    e.click(p(0.0, 0.0)); // the start: a tangent arc has no direction yet
    e.poly_mode = PolyMode::Lines;
    e.click(p(10.0, 0.0));
    e.poly_mode = PolyMode::ArcTangent;
    e.click(p(15.0, 5.0)); // leaves to the right, turns up: a quarter circle of radius 5
    assert!(e.poly.len() > 3);
    let first = e.poly[2];
    assert!(first.y.abs() < 0.2 && first.x > 10.0, "leaves along the line: {first:?}");
    assert!(e.poly.last().unwrap().dist(p(15.0, 5.0)) < 1e-9);
}

#[test]
fn a_circle_and_a_rounded_rectangle_are_confirmed_at_once() {
    let mut e = BoardEditor::default();
    e.tool = Tool::Zone;
    e.zone_net = "GND".into();
    e.poly_mode = PolyMode::Circle;
    e.click(p(10.0, 10.0));
    assert!(e.board.zones.is_empty(), "the centre alone is not a shape");
    e.click(p(15.0, 10.0));
    assert_eq!(e.board.zones.len(), 1);
    assert!((area(&e.board.zones[0].outline()) - std::f64::consts::PI * 25.0).abs() < 1.0);
    e.selected = None; // no pour selected: the next shape is a pour of its own
    e.poly_mode = PolyMode::Rect;
    e.shape_round = 2.0;
    e.click(p(30.0, 0.0));
    e.click(p(50.0, 10.0));
    assert_eq!(e.board.zones.len(), 2);
    let r = &e.board.zones[1].outline();
    assert!(r.len() > 4 && area(r) < 200.0 && area(r) > 190.0, "rounded corners: {} points, area {}", r.len(), area(r));
}

#[test]
fn a_shape_that_takes_away_can_be_a_circle_too() {
    let mut e = BoardEditor::default();
    e.tool = Tool::Zone;
    e.zone_net = "VNEG".into();
    set_poly(&mut e, &[p(0.0, 0.0), p(40.0, 0.0), p(40.0, 40.0), p(0.0, 40.0)]);
    e.finish_polygon();
    e.zone_op = pcb_core::model::ShapeOp::Sub;
    e.poly_mode = PolyMode::Circle;
    e.click(p(20.0, 20.0));
    e.click(p(23.0, 20.0));
    assert_eq!(e.board.zones.len(), 1);
    assert_eq!(e.board.zones[0].holes().len(), 1);
    assert!((area(&e.board.zones[0].holes()[0]) - std::f64::consts::PI * 9.0).abs() < 0.5);
    assert!(!e.board.zones[0].contains(p(20.0, 20.0)) && e.board.zones[0].contains(p(5.0, 5.0)));
    // a right click drops the centre that was clicked
    e.click(p(30.0, 30.0));
    assert!(e.pending.is_some());
    e.leave_tool();
    assert!(e.pending.is_none() && e.tool == Tool::Zone);
}

#[test]
fn the_mode_changes_while_drawing_and_the_last_corner_can_be_taken_back() {
    let mut e = BoardEditor::default();
    e.tool = Tool::Zone;
    e.zone_net = "GND".into();
    e.click(p(0.0, 0.0));
    e.click(p(10.0, 0.0));
    e.set_poly_mode(PolyMode::ArcThrough); // what the menu and the key A do, without losing the corners
    e.click(p(13.0, 5.0));
    assert!(e.arc_mid.is_some());
    e.set_poly_mode(PolyMode::Lines);
    assert!(e.arc_mid.is_none() && e.poly.len() == 2, "the half-made arc is dropped, the corners stay");
    e.click(p(10.0, 10.0));
    e.poly_back();
    assert_eq!((e.poly.len(), e.poly_verts.len()), (2, 2));
    e.set_poly_mode(PolyMode::ArcTangent);
    e.click(p(15.0, 5.0));
    assert!(e.poly.len() > 3 && e.poly_verts.len() == 3 && e.poly_verts[1].arc_mid.is_some());
    e.poly_back();
    assert!(e.poly_verts[1].arc_mid.is_none(), "taking the arc's end back makes the corner before it a plain one again");
    assert_eq!(e.poly.len(), 2);
}

#[test]
fn a_shape_that_touches_nothing_of_the_net_is_said_to_be_an_island() {
    let mut e = BoardEditor::default();
    e.tool = Tool::Zone;
    e.zone_net = "VNEG".into();
    let mut pad = Pad::new(p(5.0, 5.0), PadShape::Circle { d: 2.0 }, None, Side::Top);
    pad.net = "VNEG".into();
    e.board.pads.push(pad);
    e.board.outline = vec![p(0.0, 0.0), p(60.0, 0.0), p(60.0, 40.0), p(0.0, 40.0)];
    set_poly(&mut e, &[p(0.0, 0.0), p(10.0, 0.0), p(10.0, 10.0), p(0.0, 10.0)]);
    e.finish_polygon();
    assert!(!e.status.contains("孤立"), "{}", e.status);
    // a second shape in the selected pour, far from the pad
    set_poly(&mut e, &[p(30.0, 20.0), p(40.0, 20.0), p(40.0, 30.0), p(30.0, 30.0)]);
    e.finish_polygon();
    assert!(e.status.contains("孤立"), "{}", e.status);
    assert_eq!(e.board.zones[0].shapes.len(), 2);
}

#[test]
fn hiding_the_parts_hides_their_pads_and_designators_but_not_loose_copper() {
    let mut e = BoardEditor::default();
    e.board.parts.push(pcb_core::Part { refdes: "R1".into(), value: "1k".into(), footprint: "R_0805".into(), pos: p(10.0, 10.0), rot: 0, side: Side::Top });
    let mut pad = Pad::new(p(10.0, 10.0), PadShape::Rect { w: 1.0, h: 1.0 }, None, Side::Top);
    pad.refdes = "R1".into();
    pad.pin = "1".into();
    e.board.pads.push(pad);
    e.board.pads.push(Pad::new(p(20.0, 10.0), PadShape::Rect { w: 1.0, h: 1.0 }, None, Side::Top)); // a loose pad
    e.board.texts.push(pcb_core::SilkText { side: Side::Top, pos: p(10.0, 12.0), height: 1.0, text: "R1".into(), refdes: "R1".into(), rot: 0, art: None, invert: false, copper: false });
    assert_eq!(e.hit_test(p(10.0, 10.0)), Some(Item::Part(0)));
    assert!(e.item_shown(Item::Part(0)) && e.item_shown(Item::Label(0)));
    e.vis.parts = false;
    assert_ne!(e.hit_test(p(10.0, 10.0)), Some(Item::Part(0)), "the part cannot be picked while it is hidden");
    assert!(!e.item_shown(Item::Part(0)) && !e.item_shown(Item::Pad(0)) && !e.item_shown(Item::Label(0)));
    assert!(e.item_shown(Item::Pad(1)), "a loose pad is not a part");
    assert_eq!(e.hit_test(p(20.0, 10.0)), Some(Item::Pad(1)));
}

#[test]
fn the_corners_of_the_selected_pour_can_be_dragged_added_and_taken_away() {
    let mut e = BoardEditor::default();
    e.tool = Tool::Zone;
    e.zone_net = "GND".into();
    set_poly(&mut e, &[p(0.0, 0.0), p(10.0, 0.0), p(10.0, 10.0), p(0.0, 10.0)]);
    e.finish_polygon();
    e.tool = Tool::Select;
    assert_eq!(e.selected, Some(Item::Zone(0)));
    // a corner is found under the pointer, and dragging moves it (and one undo puts it back)
    let h = e.zone_handle_at(p(10.05, 0.05)).expect("the corner (10, 0)");
    assert_eq!((h.shape, h.vert, h.mid), (0, 1, false));
    e.start_vertex_drag(h);
    e.drag_vertex(p(12.0, -1.0));
    e.vdrag = None;
    assert_eq!(e.board.zones[0].shapes[0].shape.verts[1].p, p(12.0, -1.0));
    e.undo();
    assert_eq!(e.board.zones[0].shapes[0].shape.verts[1].p, p(10.0, 0.0));
    e.selected = Some(Item::Zone(0)); // undo drops the selection
    // a double click on an edge puts a corner there
    let (zone, shape, vert, at) = e.zone_edge_at(p(5.0, 0.1)).expect("the bottom edge");
    e.insert_zone_vertex(zone, shape, vert, at);
    assert_eq!(e.board.zones[0].shapes[0].shape.verts.len(), 5);
    assert_eq!(e.vsel.map(|v| v.vert), Some(1), "the new corner is the picked one");
    // Delete takes the picked corner away, not the pour
    assert!(e.delete_picked_vertex());
    assert_eq!((e.board.zones.len(), e.board.zones[0].shapes[0].shape.verts.len()), (1, 4));
    // a line made an arc: its middle point is a handle of its own
    e.board.zones[0].shapes[0].shape.make_arc(0);
    let mid = e.board.zones[0].shapes[0].shape.verts[0].arc_mid.unwrap();
    let h = e.zone_handle_at(mid).expect("the middle point of the arc");
    assert!(h.mid);
    e.start_vertex_drag(h);
    e.drag_vertex(p(5.0, -4.0));
    e.vdrag = None;
    assert_eq!(e.board.zones[0].shapes[0].shape.verts[0].arc_mid, Some(p(5.0, -4.0)));
    // a corner cut, then every corner that is left between straight sides rounded, each undone in one step
    let before = e.board.zones[0].shapes[0].shape.clone();
    let ask = |all: bool, how| crate::corners::Ask { all, how, size: 1.0 };
    e.soften_zone(0, Some((0, 2)), ask(false, pcb_core::shape::Soften::Cut));
    assert_eq!(e.board.zones[0].shapes[0].shape.verts.len(), before.verts.len() + 1);
    e.undo();
    e.soften_zone(0, None, ask(true, pcb_core::shape::Soften::Round));
    assert!(e.board.zones[0].shapes[0].shape.verts.iter().filter(|v| v.arc_mid.is_some()).count() == 3, "two corners beside the arc stay");
    e.undo();
    assert_eq!(e.board.zones[0].shapes[0].shape, before);
    // nothing of this works when the pour is not the selected one
    e.selected = None;
    assert!(e.zone_handle_at(p(10.0, 0.0)).is_none() && e.zone_edge_at(p(5.0, 0.0)).is_none());
}

#[test]
fn closing_a_polygon_by_clicking_the_first_point() {
    let mut e = BoardEditor::default();
    e.tool = Tool::Zone;
    for q in [p(2.0, 2.0), p(8.0, 2.0), p(8.0, 8.0)] {
        e.click(q);
    }
    assert!(e.board.zones.is_empty());
    e.click(p(2.0, 2.0));
    assert_eq!(e.board.zones.len(), 1);
    assert!(e.poly.is_empty());
}

#[test]
fn window_and_crossing_boxes_select_differently() {
    let mut e = BoardEditor::default();
    e.board.tracks.push(Track { side: Side::Top, a: p(5.0, 5.0), b: p(10.0, 5.0), width: 0.25 }); // inside
    e.board.tracks.push(Track { side: Side::Top, a: p(8.0, 5.0), b: p(25.0, 5.0), width: 0.25 }); // leaves the box
    e.board.vias.push(Via { pos: p(6.0, 8.0), diameter: 0.6, drill: 0.3, net: String::new() });
    e.board.zones.push(Zone::new("GND", Side::Top, vec![p(0.0, 0.0), p(40.0, 0.0), p(40.0, 40.0), p(0.0, 40.0)]));
    let (a, b) = (p(3.0, 3.0), p(12.0, 10.0));
    let window = e.items_in_box(a, b, false);
    assert!(window.contains(&Item::Track(0)) && window.contains(&Item::Via(0)));
    assert!(!window.contains(&Item::Track(1)), "only partly inside");
    let crossing = e.items_in_box(a, b, true);
    assert!(crossing.contains(&Item::Track(1)));
    // a box inside the big pour does not grab it; one crossing its edge does
    assert!(!crossing.contains(&Item::Zone(0)));
    assert!(e.items_in_box(p(-2.0, 10.0), p(2.0, 12.0), true).contains(&Item::Zone(0)));
    // objects on a hidden layer are skipped (vias belong to both layers)
    e.vis.top = false;
    assert_eq!(e.items_in_box(a, b, true), vec![Item::Via(0)]);
}

#[test]
fn group_move_and_delete() {
    let mut e = BoardEditor::default();
    e.board.tracks.push(Track { side: Side::Top, a: p(5.0, 5.0), b: p(10.0, 5.0), width: 0.25 });
    e.board.vias.push(Via { pos: p(6.0, 8.0), diameter: 0.6, drill: 0.3, net: String::new() });
    e.board.holes.push(Hole::new(p(30.0, 30.0), 3.2));
    let items = e.items_in_box(p(3.0, 3.0), p(12.0, 10.0), false);
    assert_eq!(items.len(), 2);
    e.set_selection(items.clone());
    assert!(e.selected.is_none() && e.multi.len() == 2);
    let g = GroupDrag { anchor: p(5.0, 5.0), orig: e.board.clone(), items };
    e.move_group(&g, 2.0, -1.0);
    assert_eq!((e.board.tracks[0].a.x, e.board.tracks[0].a.y), (7.0, 4.0));
    assert_eq!((e.board.vias[0].pos.x, e.board.vias[0].pos.y), (8.0, 7.0));
    assert_eq!(e.board.holes[0].pos.x, 30.0, "unselected objects stay");
    // moving again from the same snapshot does not accumulate
    e.move_group(&g, 1.0, 0.0);
    assert_eq!(e.board.tracks[0].a.x, 6.0);
    e.delete_multi();
    assert!(e.board.tracks.is_empty() && e.board.vias.is_empty() && e.board.holes.len() == 1);
    e.undo();
    assert_eq!(e.board.tracks.len(), 1);
}

#[test]
fn picking_and_deleting() {
    let mut e = BoardEditor::default();
    e.board.tracks.push(Track { side: Side::Top, a: p(5.0, 5.0), b: p(15.0, 5.0), width: 0.25 });
    e.board.zones.push(Zone::new("GND", Side::Top, vec![p(20.0, 20.0), p(30.0, 20.0), p(30.0, 30.0), p(20.0, 30.0)]));
    assert!(matches!(e.hit_test(p(10.0, 5.1)), Some(Item::Track(0))));
    assert!(matches!(e.hit_test(p(25.0, 25.0)), Some(Item::Zone(0))), "inside a zone selects it");
    assert!(e.hit_test(p(40.0, 5.0)).is_none());
    // hidden layers cannot be picked
    e.vis.top = false;
    assert!(e.hit_test(p(10.0, 5.1)).is_none());
    e.vis.top = true;

    e.delete(Item::Track(0));
    e.delete(Item::Zone(0));
    assert!(e.board.tracks.is_empty() && e.board.zones.is_empty());
    e.undo();
    assert_eq!(e.board.zones.len(), 1);
    e.undo();
    assert_eq!(e.board.tracks.len(), 1);
}

#[test]
fn parts_cannot_be_deleted_from_the_board() {
    let mut e = BoardEditor::default();
    e.board.set_part(pcb_core::Part { refdes: "R1".into(), value: "1k".into(), footprint: "R_0805".into(), pos: p(10.0, 10.0), rot: 0, side: Side::Top }).unwrap();
    e.delete(Item::Part(0));
    assert_eq!(e.board.parts.len(), 1);
    assert!(e.status.contains("回路図"));
    assert!(e.undo.is_empty());
}

#[test]
fn fab_files_include_assembly_csv() {
    let mut e = BoardEditor::default();
    e.board.name = "unit".into();
    e.board.set_part(pcb_core::Part { refdes: "R1".into(), value: "1k".into(), footprint: "R_0805".into(), pos: p(10.0, 10.0), rot: 0, side: Side::Top }).unwrap();
    let dir = std::env::temp_dir().join(format!("circuitcad_fab_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let n = e.write_fab_files(&dir).unwrap();
    assert_eq!(n, 13); // 9 Gerber/drill files + the paste of the top + BOM + CPL + shopping list
    assert!(std::fs::read_to_string(dir.join("unit-BOM.csv")).unwrap().contains("R1"));
    assert!(std::fs::read_to_string(dir.join("unit-CPL.csv")).unwrap().contains("R1,10.0000mm"));
    assert!(std::fs::read_to_string(dir.join("unit-shopping.csv")).unwrap().contains("R1"));
    assert!(dir.join("unit_gerber.zip").exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn flipping_the_selected_part_is_undoable() {
    let mut e = BoardEditor::default();
    e.board.set_part(pcb_core::Part { refdes: "R1".into(), value: "1k".into(), footprint: "R_0805".into(), pos: p(10.0, 10.0), rot: 0, side: Side::Top }).unwrap();
    e.flip_selected_part(); // nothing selected: no-op
    assert!(e.undo.is_empty());
    e.selected = Some(Item::Part(0));
    e.flip_selected_part();
    assert_eq!(e.board.parts[0].side, Side::Bottom);
    assert!(e.board.pads.iter().all(|q| q.side == Side::Bottom));
    assert!(e.status.contains("裏面"), "{}", e.status);
    e.flip_selected_part();
    assert_eq!(e.board.parts[0].side, Side::Top);
    e.undo();
    assert_eq!(e.board.parts[0].side, Side::Bottom);
    e.undo();
    assert_eq!(e.board.parts[0].side, Side::Top);
}

#[test]
fn pads_on_a_hidden_side_cannot_be_picked() {
    let mut e = BoardEditor::default();
    e.board.set_part(pcb_core::Part { refdes: "R1".into(), value: "1k".into(), footprint: "R_0805".into(), pos: p(10.0, 10.0), rot: 0, side: Side::Bottom }).unwrap();
    let on_pad = e.board.pads[0].pos;
    e.side = Side::Bottom;
    assert!(matches!(e.hit_test(on_pad), Some(Item::Part(0))));
    e.vis.bottom = false;
    assert!(e.hit_test(on_pad).is_none());
}

#[test]
fn only_the_layer_being_worked_on_can_be_picked_unless_that_is_switched_off() {
    let mut e = BoardEditor::default();
    e.board.set_part(pcb_core::Part { refdes: "R1".into(), value: "1k".into(), footprint: "R_0805".into(), pos: p(10.0, 10.0), rot: 0, side: Side::Bottom }).unwrap();
    e.board.tracks.push(Track { side: Side::Bottom, a: p(20.0, 10.0), b: p(30.0, 10.0), width: 0.25 });
    e.board.vias.push(Via { pos: p(25.0, 20.0), diameter: 0.6, drill: 0.3, net: String::new() });
    let (on_pad, on_track, on_via) = (e.board.pads[0].pos, p(25.0, 10.0), p(25.0, 20.0));
    // working on the top: the bottom part and track are out of reach, the via (through the board) is not
    e.side = Side::Top;
    assert!(e.hit_test(on_pad).is_none() && e.hit_test(on_track).is_none());
    assert!(matches!(e.hit_test(on_via), Some(Item::Via(0))));
    // the lock is for clicks: a rubber band takes both sides (unless that is switched off)
    let all = e.items_in_box(p(0.0, 0.0), p(40.0, 30.0), true);
    assert!(all.contains(&Item::Via(0)) && all.contains(&Item::Track(0)) && all.contains(&Item::Part(0)), "a box takes the other layer along: {all:?}");
    e.box_both_sides = false;
    let all = e.items_in_box(p(0.0, 0.0), p(40.0, 30.0), true);
    assert_eq!(all, vec![Item::Via(0)], "with the switch off a box does not take the other layer along");
    // on the bottom they are reachable; so they are with the switch off
    e.side = Side::Bottom;
    assert!(matches!(e.hit_test(on_pad), Some(Item::Part(0))) && matches!(e.hit_test(on_track), Some(Item::Track(0))));
    e.side = Side::Top;
    e.pick.active_side_only = false;
    assert!(matches!(e.hit_test(on_track), Some(Item::Track(0))));
}

#[test]
fn a_fixed_part_is_not_dragged_turned_flipped_or_carried_along() {
    let mut e = BoardEditor::default();
    e.board.set_part(pcb_core::Part { refdes: "R1".into(), value: "1k".into(), footprint: "R_0805".into(), pos: p(10.0, 10.0), rot: 0, side: Side::Top }).unwrap();
    e.board.set_part(pcb_core::Part { refdes: "R2".into(), value: "1k".into(), footprint: "R_0805".into(), pos: p(20.0, 10.0), rot: 0, side: Side::Top }).unwrap();
    e.board.locked_parts.push("R1".into());
    assert!(e.is_locked_item(&Item::Part(0)) && !e.is_locked_item(&Item::Part(1)));
    // it can still be selected (to unlock it), but a flip is refused
    e.selected = Some(Item::Part(0));
    e.flip_selected_part();
    assert_eq!(e.board.parts[0].side, Side::Top);
    assert!(e.status.contains("固定"), "{}", e.status);
    // a group move leaves it where it is and takes the other part along
    let g = GroupDrag { anchor: p(0.0, 0.0), orig: e.board.clone(), items: vec![Item::Part(0), Item::Part(1)] };
    e.move_group(&g, 5.0, 0.0);
    assert_eq!(e.board.parts[0].pos, p(10.0, 10.0));
    assert_eq!(e.board.parts[1].pos, p(25.0, 10.0));
    // it is saved with the board
    let json = serde_json::to_string(&e.board).unwrap();
    let back: pcb_core::Board = serde_json::from_str(&json).unwrap();
    assert!(back.is_locked("R1") && !back.is_locked("R2"));
    // an old file without the field loads with nothing fixed
    let mut v: serde_json::Value = serde_json::from_str(&json).unwrap();
    v.as_object_mut().unwrap().remove("locked_parts");
    assert!(serde_json::from_value::<pcb_core::Board>(v).unwrap().locked_parts.is_empty());
}

#[test]
fn parts_switched_off_in_the_picking_filter_stay_out_of_boxes_and_clicks() {
    let mut e = BoardEditor::default();
    e.board.set_part(pcb_core::Part { refdes: "R1".into(), value: "1k".into(), footprint: "R_0805".into(), pos: p(10.0, 10.0), rot: 0, side: Side::Top }).unwrap();
    e.board.vias.push(Via { pos: p(10.0, 10.0), diameter: 0.6, drill: 0.3, net: String::new() });
    e.pick.parts = false;
    let items = e.items_in_box(p(0.0, 0.0), p(40.0, 30.0), false);
    assert!(items.iter().all(|i| !matches!(i, Item::Part(_))) && items.contains(&Item::Via(0)), "{items:?}");
    let on_pad = e.board.pads[0].pos;
    assert!(!matches!(e.hit_test(on_pad), Some(Item::Part(_))));
}

#[test]
fn connections_and_unrouted_lines_are_kept_until_the_board_changes() {
    let mut e = BoardEditor::default();
    for (x, name) in [(10.0, "R1"), (20.0, "R2")] {
        e.board.set_part(pcb_core::Part { refdes: name.into(), value: "1k".into(), footprint: "R_0805".into(), pos: p(x, 10.0), rot: 0, side: Side::Top }).unwrap();
    }
    for pad in e.board.pads.iter_mut() {
        pad.net = "N".into(); // every pad on one net: they must be connected
    }
    let first = e.cached_airwires();
    assert!(!first.is_empty());
    assert!(std::rc::Rc::ptr_eq(&first, &e.cached_airwires()), "nothing changed: the same result is reused");
    let c1 = e.cached_connectivity();
    assert!(std::rc::Rc::ptr_eq(&c1, &e.cached_connectivity()));
    // connect everything with a track: the unrouted lines are worked out again and become fewer
    let pads: Vec<Point> = e.board.pads.iter().map(|q| q.pos).collect();
    for w in pads.windows(2) {
        e.board.tracks.push(Track { side: Side::Top, a: w[0], b: w[1], width: 0.25 });
    }
    let after = e.cached_airwires();
    assert!(after.is_empty(), "{} left", after.len());
    assert!(!std::rc::Rc::ptr_eq(&c1, &e.cached_connectivity()));
}

#[test]
fn a_group_turns_about_its_own_middle_and_four_turns_come_back() {
    let mut e = BoardEditor::default();
    for (x, name) in [(10.0, "R1"), (20.0, "R2")] {
        e.board.set_part(pcb_core::Part { refdes: name.into(), value: "1k".into(), footprint: "R_0805".into(), pos: p(x, 10.0), rot: 0, side: Side::Top }).unwrap();
    }
    e.board.tracks.push(Track { side: Side::Top, a: p(10.0, 10.0), b: p(20.0, 10.0), width: 0.25 });
    let items = vec![Item::Part(0), Item::Part(1), Item::Track(0)];
    let before = e.board.parts.iter().map(|q| q.pos).collect::<Vec<_>>();
    e.rotate_group(&items);
    // the pair was side by side about (15, 10): now one above the other about the same middle
    let after = e.board.parts.iter().map(|q| q.pos).collect::<Vec<_>>();
    assert_eq!((after[0], after[1]), (p(15.0, 5.0), p(15.0, 15.0)));
    assert_eq!(e.board.parts[0].rot, 1);
    assert_eq!((e.board.tracks[0].a, e.board.tracks[0].b), (after[0], after[1]));
    for _ in 0..3 {
        e.rotate_group(&items);
    }
    assert_eq!(e.board.parts.iter().map(|q| q.pos).collect::<Vec<_>>(), before);
}

#[test]
fn a_designator_turns_by_itself_and_keeps_the_turn_when_the_part_moves() {
    let mut e = BoardEditor::default();
    e.board.set_part(pcb_core::Part { refdes: "R1".into(), value: "1k".into(), footprint: "R_0805".into(), pos: p(10.0, 10.0), rot: 0, side: Side::Top }).unwrap();
    let (w, h) = e.board.texts[0].size();
    assert!(e.board.turn_label("R1"));
    assert_eq!(e.board.texts[0].size(), (h, w));
    e.board.place_part("R1", p(20.0, 10.0), 0);
    assert_eq!(e.board.texts[0].rot, 1, "placing the part again keeps the turn");
}

#[test]
fn routing_and_vias_snap_to_track_ends_and_the_router_grid_fits_the_editor_grid() {
    // the router's pitch divides the editor's grid, so every grid point is a router point too
    for grid in [0.5, 0.25, 1.0, 1.27, 2.54, 0.1] {
        let pitch = actions::route_pitch(grid);
        let k = grid / pitch;
        assert!((k - k.round()).abs() < 1e-9 && pitch <= 0.25 + 1e-9, "grid {grid}: pitch {pitch}");
    }
    assert_eq!(actions::route_pitch(0.0), 0.2);
    // a track end that is off the editor's grid (as the router leaves them) is snapped to, not the grid point beside it
    let mut e = BoardEditor::default();
    e.grid = 0.5;
    e.zoom = 20.0;
    e.board.tracks.push(Track { side: Side::Top, a: p(10.1, 10.0), b: p(10.35, 10.25), width: 0.25 });
    assert_eq!(e.snap_object(p(10.4, 10.2)), Some(p(10.35, 10.25)));
    assert_eq!(e.snap_object(p(14.0, 14.0)), None);
    // tracks of the other layer do not attract while working on this one
    e.side = Side::Bottom;
    assert_eq!(e.snap_object(p(10.4, 10.2)), None);
}

mod order_flow {
    use super::*;
    use pcb_core::fab::{self, Level};

    fn routed_editor() -> BoardEditor {
        let mut e = BoardEditor::default();
        e.board = Board::new("demo", 30.0, 20.0);
        for (x, name) in [(5.0, "A"), (25.0, "A")] {
            let mut p = Pad::new(Point::new(x, 10.0), PadShape::Rect { w: 1.0, h: 1.0 }, None, Side::Top);
            p.net = name.into();
            e.board.pads.push(p);
        }
        e.board.tracks.push(Track { side: Side::Top, a: Point::new(5.0, 10.0), b: Point::new(25.0, 10.0), width: 0.25 });
        e
    }

    #[test]
    fn opening_the_window_runs_the_checks_and_a_finished_board_is_ready() {
        let mut e = routed_editor();
        e.open_order();
        assert!(e.order.open && e.order.ran);
        assert!(fab::ready(&e.order.checks), "{:?}", e.order.checks.iter().map(|c| &c.title).collect::<Vec<_>>());
    }

    /// What must be fixed comes first with its explanation open, every tab draws, and an edit after the check is noticed.
    #[test]
    fn the_checks_are_in_the_order_of_their_weight_and_every_tab_draws() {
        let mut e = routed_editor();
        e.board.tracks.clear();
        e.open_order();
        let rank = |l: Level| [Level::Error, Level::Warn, Level::Info, Level::Ok].iter().position(|x| *x == l);
        assert!(e.order.checks.windows(2).all(|w| rank(w[0].level) <= rank(w[1].level)));
        assert_eq!((e.order.checks[0].level, e.order.shown), (Level::Error, Some(0)));
        let ctx = egui::Context::default();
        for tab in super::super::OrderTab::ALL {
            e.order.tab = tab;
            let mut out = ctx.run_ui(Default::default(), |ui| e.order_window(ui.ctx()));
            out.textures_delta.clear();
        }
        assert!(e.order.preview.is_some(), "the picture is made when its tab opens");
        assert_eq!(e.order.checked_rev, e.rev);
        e.checkpoint();
        assert_ne!(e.order.checked_rev, e.rev);
    }

    #[test]
    fn choosing_a_fab_and_applying_it_changes_the_rules_and_drawing_defaults() {
        let mut e = routed_editor();
        e.order.fab_id = "oshpark".into();
        let f = e.selected_fab().unwrap();
        e.apply_fab(f);
        assert!((e.board.rules.min_drill - 0.254).abs() < 1e-9);
        assert!((e.board.rules.edge_clearance - 0.381).abs() < 1e-9);
        assert!((e.via_drill - f.via_drill).abs() < 1e-9);
        e.undo();
        assert!((e.board.rules.min_drill - 0.3).abs() < 1e-9, "one undo restores the rules");
        // an unrouted board blocks the order
        e.board.tracks.clear();
        e.run_checks();
        assert!(e.order.checks.iter().any(|c| c.level == Level::Error && c.title.contains("未配線")));
    }

    #[test]
    fn the_preview_is_built_from_the_exported_files() {
        let mut e = routed_editor();
        let ctx = egui::Context::default();
        e.build_preview(&ctx).expect("preview");
        let pv = e.order.preview.as_ref().unwrap();
        assert_eq!(pv.drills.len(), 0, "no holes on this board");
        assert!((pv.size_mm.0 - 30.0).abs() < 1e-6);
        e.order.preview.as_mut().unwrap().bottom = true;
        e.repaint_preview(&ctx);
    }
}

#[test]
fn the_steps_tab_opens_the_step_the_board_is_at() {
    use super::panel::Step;
    let mut e = BoardEditor::default();
    assert_eq!(e.current_step(), Step::Place, "an empty board: place the parts");
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples/rlc_board.pcbjson");
    e.board = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    assert_eq!(e.current_step(), Step::Check, "the sample is routed: check it");
    e.run_drc();
    assert_eq!(e.current_step(), Step::Order, "the DRC passed: order it");
    e.checkpoint();
    assert_eq!(e.current_step(), Step::Check, "an edit after the DRC: check again");
}

#[test]
fn shipped_example_boards_can_be_previewed() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
    let mut n = 0;
    for entry in std::fs::read_dir(dir).unwrap().flatten() {
        if entry.path().extension().is_some_and(|x| x == "pcbjson") {
            let board: Board = serde_json::from_str(&std::fs::read_to_string(entry.path()).unwrap()).unwrap();
            let pv = pcb_core::gerber_view::Preview::from_files(&export::fab_files(&board), 800).unwrap_or_else(|e| panic!("{}: {e}", entry.path().display()));
            assert!(pv.size_mm.0 > 5.0, "{}", entry.path().display());
            let checks = pcb_core::fab::preflight(&board, pcb_core::fab::preset("jlcpcb"));
            assert!(!checks.is_empty());
            // the samples are tidy: no sharp corners, bypass capacitors where an IC needs them
            assert!(pcb_core::drc::acute_angle_checks(&board).is_empty(), "{}", entry.path().display());
            assert!(pcb_core::drc::decoupling_checks(&board).is_empty(), "{}", entry.path().display());
            assert!(pcb_core::drc::zone_checks(&board).is_empty(), "{}: {:?}", entry.path().display(), pcb_core::drc::zone_checks(&board));
            n += 1;
        }
    }
    assert!(n >= 1, "no example boards found");
}

#[test]
fn widening_a_net_to_its_current_is_undoable_and_only_touches_that_net() {
    let mut e = BoardEditor::default();
    for (x, net) in [(5.0, "VIN"), (25.0, "VIN"), (5.0, "SIG"), (25.0, "SIG")] {
        let y = if net == "VIN" { 10.0 } else { 20.0 };
        let mut pad = Pad::new(p(x, y), PadShape::Circle { d: 1.6 }, Some(0.8), Side::Top);
        pad.net = net.into();
        e.board.pads.push(pad);
    }
    e.board.tracks.push(Track { side: Side::Top, a: p(5.0, 10.0), b: p(25.0, 10.0), width: 0.25 });
    e.board.tracks.push(Track { side: Side::Top, a: p(5.0, 20.0), b: p(25.0, 20.0), width: 0.25 });
    assert_eq!(e.board_nets(), vec!["VIN".to_string(), "SIG".to_string()]);
    // nothing declared: nothing to widen
    assert_eq!(e.widen_net_to_need("VIN"), 0);
    e.board.net_currents.insert("VIN".into(), 2.0);
    assert_eq!(e.widen_net_to_need("VIN"), 1);
    assert!(e.board.tracks[0].width > 0.6, "{}", e.board.tracks[0].width);
    assert!((e.board.tracks[1].width - 0.25).abs() < 1e-9, "the signal net keeps its width");
    // already wide enough: a second call changes nothing and leaves no extra undo step
    let steps = e.undo.len();
    assert_eq!(e.widen_net_to_need("VIN"), 0);
    assert_eq!(e.undo.len(), steps);
    e.undo();
    assert!((e.board.tracks[0].width - 0.25).abs() < 1e-9);
}

#[test]
fn rounded_outlines_from_the_panel_helpers_are_undoable_and_keep_their_size() {
    let mut e = BoardEditor::default();
    e.size_r = 4.0;
    e.checkpoint();
    e.set_outline_box(0.0, 0.0, 40.0, 25.0);
    assert!(e.board.outline.len() > 8, "{}", e.board.outline.len());
    let (lo, hi) = e.board.bounds().unwrap();
    assert!((hi.x - lo.x - 40.0).abs() < 1e-6 && (hi.y - lo.y - 25.0).abs() < 1e-6);
    // radius 0 gives the plain rectangle again
    e.size_r = 0.0;
    e.set_outline_box(0.0, 0.0, 40.0, 25.0);
    assert_eq!(e.board.outline.len(), 4);
    // rounding the current outline, then undo
    e.size_r = 3.0;
    e.checkpoint();
    e.board.outline = pcb_core::outline::round_corners(&e.board.outline, e.size_r);
    assert!(e.board.outline.len() > 8);
    e.undo();
    assert_eq!(e.board.outline.len(), 4);
}

#[test]
fn right_click_in_the_board_editor_confirms_the_drawing_then_returns_to_select() {
    let mut e = BoardEditor::default();
    e.tool = Tool::Track;
    e.pending = Some(p(5.0, 5.0));
    assert!(e.leave_tool());
    assert!(matches!(e.tool, Tool::Track) && e.pending.is_none(), "the first right click ends the track, the tool stays");
    assert!(e.leave_tool() && matches!(e.tool, Tool::Select), "the second one returns to Select");
    // a polygon of 3+ points is closed by the right click, a shorter one is dropped
    e.tool = Tool::OutlinePoly;
    set_poly(&mut e, &vec![p(0.0, 0.0), p(20.0, 0.0), p(20.0, 10.0)]);
    assert!(e.leave_tool() && e.poly.is_empty() && matches!(e.tool, Tool::OutlinePoly));
    assert_eq!(e.board.outline.len(), 3, "the polygon became the outline");
    e.poly.push(p(0.0, 0.0));
    assert!(e.leave_tool() && e.poly.is_empty() && e.board.outline.len() == 3);
    assert!(e.leave_tool() && matches!(e.tool, Tool::Select));
    assert!(!e.leave_tool());
    // in the Select tool with nothing drawn, it lets the selection go (one part, or several)
    e.selected = Some(Item::Part(0));
    e.multi = vec![Item::Part(0), Item::Part(1)];
    assert!(e.leave_tool() && e.selected.is_none() && e.multi.is_empty());
    assert!(!e.leave_tool());
}

#[test]
fn layer_count_changes_and_the_layer_key_walks_through_them() {
    let mut e = BoardEditor::default();
    assert_eq!(e.next_layer(), Side::Bottom, "two layers: top <-> bottom as before");
    e.set_layer_count(4);
    assert_eq!(e.board.copper_layers().len(), 4);
    assert_eq!(e.next_layer(), Side::Inner(1));
    e.side = Side::Inner(2);
    assert_eq!(e.next_layer(), Side::Bottom);
    assert_eq!(e.layer_order().last(), Some(&Side::Inner(2)), "the working layer is drawn last");
    // a part or pad is never put on an inner layer
    assert_eq!(e.side.outer(), Side::Top);
}

#[test]
fn fewer_layers_are_refused_while_copper_is_on_the_removed_ones() {
    let mut e = BoardEditor::default();
    e.set_layer_count(4);
    e.board.tracks.push(Track { side: Side::Inner(2), a: p(1.0, 1.0), b: p(5.0, 1.0), width: 0.25 });
    e.set_layer_count(2);
    assert_eq!(e.board.inner_layers, 2, "refused");
    assert!(e.status.contains("内層"), "{}", e.status);
    e.board.tracks.clear();
    e.side = Side::Inner(1);
    e.set_layer_count(2);
    assert_eq!((e.board.inner_layers, e.side), (0, Side::Top));
    e.undo();
    assert_eq!(e.board.inner_layers, 2, "undo brings the layers back");
}

#[test]
fn a_pair_is_added_routed_and_undone() {
    let mut e = BoardEditor::default();
    e.board = Board::new("t", 60.0, 30.0);
    for (x, net, y) in [(5.0, "USB_DP", 10.0), (5.0, "USB_DM", 11.0), (50.0, "USB_DP", 10.0), (50.0, "USB_DM", 11.0)] {
        let mut pad = Pad::new(p(x, y), PadShape::Rect { w: 0.3, h: 0.3 }, None, Side::Top);
        pad.net = net.into();
        e.board.pads.push(pad);
    }
    e.track_width = 0.2;
    e.grid = 0.0;
    let found = pcb_core::diffpair::suggest_pairs(&e.board_nets());
    assert_eq!(found.len(), 1);
    e.board.diff_pairs = found;
    e.route_pair_at(0);
    assert!(ratsnest(&e.board).is_empty(), "{}", e.status);
    assert!(pcb_core::diffpair::check_pairs(&e.board).iter().all(|v| !v.message.contains("片方だけ")));
    e.undo();
    assert!(e.board.tracks.is_empty(), "one undo removes the whole pair route");
}

fn two_net_editor() -> BoardEditor {
    let mut e = BoardEditor::default();
    e.board = Board::new("t", 40.0, 30.0);
    for (x, y, net) in [(5.0, 12.0, "B"), (35.0, 12.0, "B")] {
        let mut pad = Pad::new(p(x, y), PadShape::Rect { w: 1.0, h: 1.0 }, None, Side::Top);
        pad.net = net.into();
        e.board.pads.push(pad);
    }
    e.board.tracks.push(Track { side: Side::Top, a: p(5.0, 12.0), b: p(20.0, 12.0), width: 0.25 });
    e.board.tracks.push(Track { side: Side::Top, a: p(20.0, 12.0), b: p(35.0, 12.0), width: 0.25 });
    e.track_width = 0.25;
    e.grid = 0.0;
    e.route_mode = RouteMode::Free;
    e.auto_route = true; // the shove belongs to the automatic route
    e
}

#[test]
fn routing_next_to_another_net_pushes_it_aside_and_undo_restores_it() {
    let mut e = two_net_editor();
    let preview = e.route_preview(p(12.0, 11.65), p(28.0, 11.65));
    assert_eq!(preview.pushed, 2, "the preview says two tracks are pushed");
    // and shows where they would go: an end of each is pushed away from the new route, and the board is untouched
    assert_eq!(preview.moved.len(), 2);
    assert!(preview.moved.iter().all(|(old, new)| (new.a.y - old.a.y).abs().max((new.b.y - old.b.y).abs()) > 0.05), "{:?}", preview.moved);
    assert_eq!(e.board.tracks[0].b.y, 12.0, "looking does not move anything");
    e.pending = Some(p(12.0, 11.65));
    e.tool = Tool::Track;
    e.click(p(28.0, 11.65));
    assert!(drc::check(&e.board).is_empty(), "{:?}", drc::check(&e.board));
    assert!(e.status.contains("押しのけ"), "{}", e.status);
    e.undo();
    assert_eq!(e.board.tracks.len(), 2);
    assert_eq!(e.board.tracks[0].b.y, 12.0, "undo brings back the original position");
}

#[test]
fn shove_can_be_turned_off() {
    let mut e = two_net_editor();
    e.shove = false;
    e.pending = Some(p(12.0, 11.65));
    e.tool = Tool::Track;
    e.click(p(28.0, 11.65));
    assert_eq!(e.board.tracks[0].b.y, 12.0);
    assert!(!drc::check(&e.board).is_empty(), "the rule is broken, as drawn");
}

#[test]
fn a_track_dragged_with_the_mouse_follows_and_undoes_in_one_step() {
    let mut e = two_net_editor();
    e.board.tracks.push(Track { side: Side::Top, a: p(10.0, 8.0), b: p(30.0, 8.0), width: 0.25 });
    let before = e.undo.len();
    e.start_track_drag(2, p(20.0, 8.0));
    e.update_track_drag(p(20.0, 9.0));
    e.update_track_drag(p(20.0, 11.65 - 8.0 + 8.0)); // all the way up beside net B
    e.finish_track_drag();
    assert_eq!(e.undo.len(), before + 1);
    assert!(drc::check(&e.board).is_empty(), "{:?}", drc::check(&e.board));
    e.undo();
    assert_eq!(e.board.tracks[2].a.y, 8.0);
}

#[test]
fn a_drag_that_goes_nowhere_leaves_no_undo_step() {
    let mut e = two_net_editor();
    let before = e.undo.len();
    e.start_track_drag(0, p(10.0, 12.0));
    e.update_track_drag(p(10.0, 12.0));
    e.finish_track_drag();
    assert_eq!(e.undo.len(), before);
}

#[test]
fn ripping_up_a_net_from_the_selected_track() {
    let mut e = two_net_editor();
    e.rip_up_selected_net(0);
    assert!(e.board.tracks.is_empty());
    assert_eq!(ratsnest(&e.board).len(), 1);
    e.undo();
    assert_eq!(e.board.tracks.len(), 2);
}

/// A board with one wide pad (3 x 0.6 mm) at (10, 10) and a small one (0.5 mm) far away at (30, 24).
fn pad_editor() -> BoardEditor {
    let mut e = BoardEditor::default();
    e.board = Board::new("t", 50.0, 40.0);
    for (x, y, w, h) in [(10.0, 10.0, 3.0, 0.6), (30.0, 24.0, 0.5, 0.5)] {
        let mut pad = Pad::new(Point::new(x, y), PadShape::Rect { w, h }, None, Side::Top);
        pad.net = "A".into();
        e.board.pads.push(pad);
    }
    e.tool = Tool::Track;
    e.track_width = 0.25;
    e.grid = 0.0;
    e.zoom = 20.0;
    e.shove = false;
    e
}

/// The legs of a route from `from` through `pts`: (length, is axis-aligned or 45 degrees).
fn legs(from: Point, pts: &[Point]) -> Vec<(f64, bool)> {
    let mut out = vec![];
    let mut prev = from;
    for q in pts {
        let (dx, dy) = ((q.x - prev.x).abs(), (q.y - prev.y).abs());
        out.push((prev.dist(*q), dx < 1e-9 || dy < 1e-9 || (dx - dy).abs() < 1e-6));
        prev = *q;
    }
    out
}

#[test]
fn a_bend_whose_straight_part_would_be_a_hair_is_laid_as_straight_diagonal_straight() {
    let mut e = pad_editor();
    e.route_mode = RouteMode::Angle45;
    let a = Point::new(0.0, 0.0);
    // the two legs differ by 0.03 mm: a straight piece of 0.03 mm would be a bump, so three pieces, each long enough
    for (p, flip) in [(Point::new(10.0, 9.97), false), (Point::new(10.0, 9.97), true), (Point::new(-9.97, 10.0), false), (Point::new(-9.97, 10.0), true)] {
        let pts = e.route_points_plain(a, p, flip);
        assert_eq!(pts.len(), 3, "{pts:?}");
        assert_eq!(*pts.last().unwrap(), p);
        for (len, ok) in legs(a, &pts) {
            assert!(ok && len >= 0.3 - 1e-9, "{pts:?}: a leg of {len} mm (ok {ok})");
        }
    }
    // a clear difference, a grid point and a point too near for three pieces keep the old two-piece way
    assert_eq!(e.route_points_plain(a, Point::new(10.0, 4.0), false).len(), 2);
    assert_eq!(e.route_points_plain(a, Point::new(10.0, 10.0), false).len(), 1);
    assert_eq!(e.route_points_plain(a, Point::new(0.5, 0.47), false).len(), 2);
}

#[test]
fn a_route_from_a_corner_point_off_the_grid_has_no_tiny_piece() {
    let mut e = pad_editor();
    e.grid = 0.5;
    e.route_mode = RouteMode::Angle45;
    // the corners are off the 0.5 mm grid (11.375, 10.175): routes to grid points
    let corner = Point::new(11.375, 10.175);
    assert!(e.pad_end_points().iter().any(|q| q.dist(corner) < 1e-9));
    let mut checked = 0;
    for ix in 0..24 {
        for iy in 0..24 {
            let target = Point::new(16.0 + ix as f64 * 0.5, 14.0 + iy as f64 * 0.5);
            if target.dist(corner) < 4.0 {
                continue;
            }
            let pts = e.route_points(corner, target);
            for (len, ok) in legs(corner, &pts) {
                assert!(ok && len > 0.28, "to {target:?}: {pts:?} has a leg of {len} mm (axis or 45: {ok})");
            }
            checked += 1;
        }
    }
    assert!(checked > 400);
}

#[test]
fn a_big_pad_snaps_at_its_four_corners_flush_with_the_track_and_a_small_one_only_at_its_centre() {
    let e = pad_editor();
    let ends = e.pad_end_points();
    // 3 x 0.6 mm pad, 0.25 mm track: the corner points are where the track's edges are flush with the pad's edges
    // (half the track's width in from each edge); the 0.5 mm pad has no corner that differs from its centre
    assert_eq!(ends.len(), 4, "{ends:?}");
    let want = [(8.625, 9.825), (8.625, 10.175), (11.375, 9.825), (11.375, 10.175)];
    for (x, y) in want {
        assert!(ends.iter().any(|q| (q.x - x).abs() < 1e-9 && (q.y - y).abs() < 1e-9), "{ends:?}");
    }
    let near_corner = Point::new(ends[0].x + 0.1, ends[0].y + 0.1);
    assert_eq!(e.snap_object(near_corner), Some(ends[0]));
    // with another tool there is no such snap
    let mut v = pad_editor();
    v.tool = Tool::Via;
    assert_ne!(v.snap_object(near_corner), Some(ends[0]));
    // a thinner track moves the corners out (the edges stay flush) ...
    let mut thin = pad_editor();
    thin.track_width = 0.2;
    assert!(thin.pad_end_points().iter().any(|q| (q.x - 11.4).abs() < 1e-9 && (q.y - 10.2).abs() < 1e-9), "{:?}", thin.pad_end_points());
    // ... a thicker one moves them in, and where the pad is then too thin to tell top and bottom apart (0.4 mm track on
    // a 0.6 mm pad) the two corners become one point on the middle line
    let mut thick = pad_editor();
    thick.track_width = 0.4;
    let t = thick.pad_end_points();
    assert_eq!(t.len(), 2, "{t:?}");
    assert!(t.iter().all(|q| (q.y - 10.0).abs() < 1e-9 && ((q.x - 10.0).abs() - 1.3).abs() < 1e-9), "{t:?}");
}

/// Fine-pitch pads like the pins of a QFN: three 0.85 x 0.3 mm pads 0.65 mm apart, of three nets, and a far pad of the
/// middle net.
fn fine_pitch_editor() -> BoardEditor {
    let mut e = pad_editor();
    e.board.pads.clear();
    for (x, y, w, h, net) in [(20.0, 10.65, 0.85, 0.3, "RTRICK"), (20.0, 10.0, 0.85, 0.3, "GND"), (20.0, 9.35, 0.85, 0.3, "VREG"), (30.0, 24.0, 0.5, 0.5, "GND")] {
        let mut pad = Pad::new(Point::new(x, y), PadShape::Rect { w, h }, None, Side::Top);
        pad.net = net.into();
        e.board.pads.push(pad);
    }
    e
}

#[test]
fn the_warning_says_a_short_when_the_route_would_join_two_nets_and_a_gap_only_when_it_is_one() {
    // pads A1 and A2 of net A, a pad G of net GND to the right, and a track from A1 up to (10, 15)
    let mut e = pad_editor();
    e.board.pads.clear();
    for (x, y, net) in [(10.0, 10.0, "A"), (10.0, 20.0, "A"), (20.0, 15.0, "GND")] {
        let mut p = Pad::new(Point::new(x, y), PadShape::Rect { w: 1.0, h: 1.0 }, None, Side::Top);
        p.net = net.into();
        e.board.pads.push(p);
    }
    e.board.tracks.push(Track { side: Side::Top, a: Point::new(10.0, 10.0), b: Point::new(10.0, 15.0), width: 0.25 });
    let end = Point::new(10.0, 15.0);
    // from the track of net A to the pad of net GND: the two nets would be joined, and the warning names them
    let short = e.route_preview(end, Point::new(20.0, 15.0));
    assert!(short.bad && short.why.contains("ショート") && short.why.contains('A') && short.why.contains("GND"), "{short:?}");
    // to the other pad of its own net: fine, and nothing is said
    let ok = e.route_preview(end, Point::new(10.0, 20.0));
    assert!(!ok.bad && ok.why.is_empty(), "{ok:?}");
    // a pad of another net 0.1 mm from the way (not touching it): it is the gap that is too small
    let mut near = Pad::new(Point::new(10.725, 17.5), PadShape::Rect { w: 1.0, h: 1.0 }, None, Side::Top);
    near.net = "B".into();
    e.board.pads.push(near);
    let gap = e.route_preview(end, Point::new(10.0, 20.0));
    assert!(gap.bad && gap.why.contains("間隔") && !gap.why.contains("ショート"), "{gap:?}");
}

#[test]
fn between_fine_pitch_pads_the_ends_leave_straight_out_of_the_end_and_never_through_the_long_side() {
    let e = fine_pitch_editor();
    let mid = Point::new(20.0, 10.0);
    // a thin pad has two points, its two ends (the track as wide as the pad is thin: one line)
    let ends = e.pad_end_points();
    let of_mid: Vec<&Point> = ends.iter().filter(|q| (q.y - 10.0).abs() < 1e-9).collect();
    assert_eq!(of_mid.len(), 2, "{ends:?}");
    assert!(of_mid.iter().all(|q| (q.x - 20.0).abs() > 0.25), "{of_mid:?}");
    // the ends of the middle pad would leave through a side that is 0.35 mm from the next pad: they go straight out of
    // the end, whichever way the cursor is
    for q in &of_mid {
        for target in [Point::new(20.0, 20.0), Point::new(20.0, 1.0), Point::new(q.x, 30.0)] {
            let lead = e.pad_lead_point(**q, target).expect("a way out");
            assert!((lead.y - 10.0).abs() < 1e-9 && (lead.x - 20.0).abs() > (q.x - 20.0).abs(), "{lead:?} out of {q:?} towards {target:?}");
        }
    }
    // from the middle of the pad with the cursor straight above or below: not up or down into the neighbours
    for target in [Point::new(20.0, 20.0), Point::new(20.0, 1.0), Point::new(20.1, 20.0)] {
        if let Some(lead) = e.pad_lead_point(mid, target) {
            assert!((lead.y - mid.y).abs() < 1e-9, "a lead {lead:?} out of the long side towards {target:?}");
        }
        for q in e.route_points(mid, target) {
            assert!(q.dist(Point::new(20.0, 10.65)) > 0.35 + 0.125 || q.y < 10.65 - 0.3, "{q:?} runs into the pad above");
        }
    }
    // the way out is still there when the cursor is beside the pad
    let lead = e.pad_lead_point(mid, Point::new(30.0, 10.0)).unwrap();
    assert!(lead.x > 20.425 + 0.4 && (lead.y - 10.0).abs() < 1e-9, "{lead:?}");
}

#[test]
fn a_corner_leaves_through_the_side_the_cursor_is_nearer_to_and_a_blocked_side_gives_way_to_the_free_one() {
    let mut e = pad_editor(); // the 3 x 0.6 mm pad at (10, 10) and a small one far away, all of net A
    let corner = Point::new(11.375, 10.175); // the top right corner: the track flush with the top and right edges
    assert!(e.pad_end_points().iter().any(|q| q.dist(corner) < 1e-9));
    // the cursor above: out through the top; the cursor to the right: out through the end
    let up = e.pad_lead_point(corner, Point::new(corner.x, corner.y + 10.0)).unwrap();
    assert!((up.x - corner.x).abs() < 1e-9 && (up.y - (corner.y + 0.125 + 0.5)).abs() < 1e-9, "{up:?}");
    let right = e.pad_lead_point(corner, Point::new(corner.x + 10.0, corner.y)).unwrap();
    assert!((right.y - corner.y).abs() < 1e-9 && (right.x - (corner.x + 0.125 + 0.5)).abs() < 1e-9, "{right:?}");
    // the cursor above, but a pad of another net just above the corner: the lead goes out through the end instead
    let mut other = Pad::new(Point::new(corner.x, corner.y + 1.0), PadShape::Rect { w: 1.0, h: 0.6 }, None, Side::Top);
    other.net = "B".into();
    e.board.pads.push(other);
    let way = e.pad_lead_point(corner, Point::new(corner.x, corner.y + 10.0)).unwrap();
    assert!((way.y - corner.y).abs() < 1e-9 && way.x > corner.x, "{way:?}");
}

#[test]
fn a_route_leaves_and_enters_a_pad_at_a_right_angle_to_its_edge() {
    let e = pad_editor();
    // the top right corner of the wide pad, the track flush with its edges: out through the end, towards the target
    let end = Point::new(11.375, 10.175);
    assert!(e.pad_end_points().iter().any(|q| q.dist(end) < 1e-9));
    let pts = e.route_points(end, Point::new(30.0, 24.0));
    // first the lead straight out of the pad's end (the track's half width plus 0.5 mm), in the direction of the target
    assert!((pts[0].y - end.y).abs() < 1e-9 && (pts[0].x - (end.x + 0.125 + 0.5)).abs() < 1e-9, "{pts:?}");
    // the end: a lead into the small pad, horizontal or vertical, ending on its centre
    let n = pts.len();
    assert_eq!(pts[n - 1], Point::new(30.0, 24.0));
    let (before, last) = (pts[n - 2], pts[n - 1]);
    assert!((before.x - last.x).abs() < 1e-9 || (before.y - last.y).abs() < 1e-9, "the way in is axis-aligned: {pts:?}");
    assert!(before.dist(last) >= 0.25 + 0.5 - 1e-9, "outside the 0.5 mm pad's edge by the lead: {pts:?}");
    // every leg is horizontal, vertical or at 45 degrees
    let mut from = end;
    for q in &pts {
        let (dx, dy) = ((q.x - from.x).abs(), (q.y - from.y).abs());
        assert!(dx < 1e-9 || dy < 1e-9 || (dx - dy).abs() < 1e-6, "{from:?} -> {q:?}");
        from = *q;
    }
}

#[test]
fn the_pad_lead_can_be_switched_off_and_does_nothing_in_the_free_mode_or_between_close_pads() {
    let mut e = pad_editor();
    let a = Point::new(10.0, 10.0);
    let b = Point::new(30.0, 24.0);
    let with = e.route_points(a, b).len();
    e.pad_lead = false;
    let plain = e.route_points(a, b);
    assert_eq!(plain, e.route_points_plain(a, b, e.bend_flip));
    assert!(with > plain.len());
    e.pad_lead = true;
    e.route_mode = RouteMode::Free;
    assert_eq!(e.route_points(a, b), vec![b]);
    e.route_mode = RouteMode::Angle45;
    // a pad 2 mm away: the leads would use it all up
    let mut near = pad_editor();
    near.board.pads[1].pos = Point::new(12.5, 10.0);
    assert_eq!(near.route_points(Point::new(10.0, 10.0), Point::new(12.5, 10.0)), near.route_points_plain(Point::new(10.0, 10.0), Point::new(12.5, 10.0), false));
}

#[test]
fn clicking_from_a_pad_lays_the_lead_and_the_tracks_stay_clear_of_other_pads() {
    let mut e = pad_editor();
    let a = Point::new(10.0, 10.0);
    let b = Point::new(30.0, 24.0);
    e.click(a);
    e.click(b);
    assert!(e.board.tracks.len() >= 3, "lead, bend(s), lead");
    assert_eq!(e.board.tracks[0].a, a);
    assert_eq!(e.board.tracks.last().unwrap().b, b);
    assert!(pcb_core::ratsnest::ratsnest(&e.board).is_empty(), "the two pads are connected");
}

/// Two pads of net A with a wall of another net between them that has a gap at the top.
fn wall_editor() -> BoardEditor {
    let mut e = BoardEditor::default();
    e.board = Board::new("t", 40.0, 30.0);
    let mut add = |x: f64, y: f64, net: &str| {
        let mut pad = Pad::new(p(x, y), PadShape::Rect { w: 1.0, h: 1.0 }, None, Side::Top);
        pad.net = net.into();
        e.board.pads.push(pad);
    };
    add(5.0, 15.0, "A");
    add(35.0, 15.0, "A");
    for k in 0..13 {
        add(20.0, 3.0 + k as f64, "W");
    }
    e.tool = Tool::Track;
    e.track_width = 0.25;
    e.grid = 0.5;
    e.zoom = 20.0;
    e.pad_lead = false;
    e.route_mode = RouteMode::Angle45;
    e
}

#[test]
fn the_automatic_route_goes_round_the_wall_and_the_manual_one_does_not_look() {
    let mut e = wall_editor();
    let (a, z) = (p(5.0, 15.0), p(35.0, 15.0));
    // manual: the plain line, straight through the wall (shown red, no search)
    let manual = e.route_preview(a, z);
    assert!(!manual.found && manual.bad, "{manual:?}");
    // automatic: a route round the wall
    e.auto_route = true;
    let auto = e.route_preview(a, z);
    assert!(auto.found && !auto.bad, "{auto:?}");
    assert_eq!(auto.tracks.first().unwrap().a, a);
    assert_eq!(auto.tracks.last().unwrap().b, z);
    assert_eq!(e.board.tracks.len(), 0, "looking does not lay anything");
    // clicking lays it, and the board stays clean and connected; one undo step
    e.pending = Some(a);
    e.click(z);
    assert!(drc::check(&e.board).is_empty(), "{:?}", drc::check(&e.board));
    assert!(ratsnest(&e.board).is_empty(), "the two pads are connected");
    assert!(e.status.contains("自動経路"), "{}", e.status);
    e.undo();
    assert!(e.board.tracks.is_empty());
}

#[test]
fn the_automatic_route_is_searched_only_towards_something_to_connect_to() {
    let mut e = wall_editor();
    e.auto_route = true;
    let a = p(5.0, 15.0);
    // the cursor is on an empty spot: the plain line (and, with the shove on, no search)
    let free = e.route_preview(a, p(30.0, 10.0));
    assert!(!free.found);
    assert!(e.on_object(p(35.0, 15.0)) && !e.on_object(p(30.0, 10.0)));
    // the router is built once for the board as it is, and again when the copper changes
    let r1 = e.router_for(None).unwrap();
    assert!(std::rc::Rc::ptr_eq(&r1, &e.router_for(None).unwrap()));
    e.board.tracks.push(Track { side: Side::Top, a: p(1.0, 1.0), b: p(2.0, 1.0), width: 0.25 });
    assert!(!std::rc::Rc::ptr_eq(&r1, &e.router_for(None).unwrap()));
}

#[test]
fn without_the_automatic_route_the_shove_is_not_used_in_routing() {
    let mut e = two_net_editor();
    e.auto_route = false;
    let preview = e.route_preview(p(12.0, 11.65), p(28.0, 11.65));
    assert_eq!(preview.pushed, 0, "manual routing leaves the other nets where they are");
    assert!(preview.bad, "and says the clearance is broken");
}

#[test]
fn the_automatic_route_goes_round_the_wall_with_the_pad_leads_on_too() {
    let mut e = wall_editor();
    e.pad_lead = true;
    e.auto_route = true;
    let (a, z) = (p(5.0, 15.0), p(35.0, 15.0));
    let auto = e.route_preview(a, z);
    println!("{:?}", auto.tracks);
    assert!(auto.found && !auto.bad, "{auto:?}");
    assert!(auto.tracks.iter().any(|t| t.a.y > 15.7 || t.b.y > 15.7), "{:?}", auto.tracks);
}

#[test]
fn lengths_are_matched_with_one_undo_step() {
    let mut e = BoardEditor::default();
    e.board = Board::new("t", 60.0, 40.0);
    for (net, y, x1) in [("A", 10.0, 50.0), ("B", 20.0, 35.0)] {
        for x in [5.0, x1] {
            let mut pad = Pad::new(p(x, y), PadShape::Rect { w: 0.8, h: 0.8 }, None, Side::Top);
            pad.net = net.into();
            e.board.pads.push(pad);
        }
        e.board.tracks.push(Track { side: Side::Top, a: p(5.0, y), b: p(x1, y), width: 0.25 });
    }
    let nets = vec!["A".to_string(), "B".to_string()];
    e.match_lengths(&nets, None);
    let (la, lb) = (pcb_core::meander::length_of(&e.board, "A"), pcb_core::meander::length_of(&e.board, "B"));
    assert!((la - lb).abs() < 0.2, "{la} {lb}: {}", e.status);
    assert!(e.status.contains("長さ合わせ"), "{}", e.status);
    assert!(drc::check(&e.board).is_empty());
    e.undo();
    assert_eq!(e.board.tracks.len(), 2, "one undo step brings back the straight lines");
    // nothing to do: no undo step is left behind
    let steps = e.undo.len();
    e.match_lengths(&["A".to_string()], None);
    assert_eq!(e.undo.len(), steps);
}

#[test]
fn the_autorouter_leaves_and_enters_pads_at_a_right_angle_when_the_pad_lead_is_on() {
    let build = |lead: bool| {
        let mut e = BoardEditor::default();
        e.board = Board::new("t", 40.0, 30.0);
        for (x, y) in [(5.0, 5.0), (30.0, 20.0)] {
            let mut pad = Pad::new(p(x, y), PadShape::Rect { w: 1.0, h: 1.0 }, None, Side::Top);
            pad.net = "A".into();
            e.board.pads.push(pad);
        }
        e.track_width = 0.25;
        e.grid = 0.5;
        e.pad_lead = lead;
        e.autoroute_now(None);
        e
    };
    let axis_aligned = |t: &Track| (t.a.x - t.b.x).abs() < 1e-9 || (t.a.y - t.b.y).abs() < 1e-9;
    let on = build(true);
    assert!(pcb_core::ratsnest::ratsnest(&on.board).is_empty(), "{}", on.status);
    assert!(drc::check(&on.board).is_empty(), "{:?}", drc::check(&on.board));
    // the track at each pad runs straight out of its edge for at least the half pad plus the lead
    for pad in [p(5.0, 5.0), p(30.0, 20.0)] {
        let t = on.board.tracks.iter().find(|t| t.a == pad || t.b == pad).unwrap();
        assert!(axis_aligned(t) && t.a.dist(t.b) >= 1.0 - 1e-6, "{t:?}");
    }
    // with the setting off, the router's own shape is left (it may end at any angle): no pad is aligned afterwards either
    let off = build(false);
    assert!(!off.status.contains("垂直"), "{}", off.status);
}

/// Frame time of the board editor with a big imported board: `cargo test --release -p app board_frame_time -- --ignored --nocapture`
#[test]
#[ignore]
fn board_frame_time() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
    let mut sch = crate::schematic::SchEditor::default();
    sch.load_path(root.join("mixed_signal.schjson"));
    let mut e = BoardEditor::default();
    e.import_from_schematic(&sch);
    println!("parts {} pads {} outline {}", e.board.parts.len(), e.board.pads.len(), e.board.outline.len());
    let ctx = egui::Context::default();
    let frame = |e: &mut BoardEditor, label: &str| {
        let mut worst = 0.0f64;
        let mut total = 0.0;
        for _ in 0..20 {
            let t = std::time::Instant::now();
            let mut out = ctx.run_ui(egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 900.0))), ..Default::default() }, |ui| {
                e.canvas(ui);
            });
            out.textures_delta.clear();
            let n_shapes = out.shapes.len();
            let prims = ctx.tessellate(out.shapes, out.pixels_per_point);
            let tris: usize = prims.iter().map(|p| match &p.primitive { egui::epaint::Primitive::Mesh(m) => m.indices.len() / 3, _ => 0 }).sum();
            if worst == 0.0 {
                println!("  shapes {n_shapes}, triangles {tris}");
            }
            let dt = t.elapsed().as_secs_f64() * 1000.0;
            worst = worst.max(dt);
            total += dt;
        }
        println!("{label}: avg {:.1} ms, worst {:.1} ms", total / 20.0, worst);
    };
    frame(&mut e, "imported");
    let mut panel_ms = 0.0;
    for _ in 0..20 {
        let t = std::time::Instant::now();
        let mut out = ctx.run_ui(egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 900.0))), ..Default::default() }, |ui| {
            e.side_panel(ui, &sch);
        });
        out.textures_delta.clear();
        panel_ms += t.elapsed().as_secs_f64() * 1000.0;
    }
    println!("side panel avg {:.1} ms", panel_ms / 20.0);
    e.fit_view(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1000.0, 800.0)));
    frame(&mut e, "fitted");
    e.vis.nets = true;
    frame(&mut e, "with net names");
    let t = std::time::Instant::now();
    let r = pcb_core::ratsnest::ratsnest(&e.board);
    println!("ratsnest {} lines {:.1} ms", r.len(), t.elapsed().as_secs_f64() * 1000.0);
    let t = std::time::Instant::now();
    let c = pcb_core::drc::connectivity(&e.board);
    let _ = c;
    println!("connectivity {:.1} ms", t.elapsed().as_secs_f64() * 1000.0);
    let t = std::time::Instant::now();
    let v = pcb_core::drc::check(&e.board);
    println!("drc {} violations {:.1} ms", v.len(), t.elapsed().as_secs_f64() * 1000.0);
}

#[test]
fn the_silk_and_copper_caches_are_kept_while_a_part_is_dragged() {
    let mut b = pcb_core::Board::new("t", 40.0, 30.0);
    for (r, x) in [("R1", 10.0), ("R2", 20.0)] {
        b.set_part(pcb_core::Part { refdes: r.into(), value: "1k".into(), footprint: "R_0603".into(), pos: p(x, 15.0), rot: 0, side: pcb_core::Side::Top }).unwrap();
    }
    b.tracks.push(pcb_core::model::Track { side: pcb_core::Side::Top, a: p(10.0, 15.0), b: p(20.0, 15.0), width: 0.25 });
    let mut e = BoardEditor::default();
    e.board = b;
    let mut silk = ribbon::SilkCache::new(&e.board);
    let tracks = e.board.tracks.clone();
    let copper = ribbon::CopperCache::new(&tracks, None, &ribbon::Covers::of(&e.board, true, true));
    e.board.place_part("R1", p(12.0, 16.0), 0);
    assert_eq!(silk.update(&e.board), 1, "only the silk of the part that moved is made again");
    let moved = ribbon::Covers::of(&e.board, true, true);
    assert!(!copper.is_for(&tracks, None, &moved, false), "the pads moved: the caps under them change");
    assert!(copper.is_for(&tracks, None, &moved, true), "but not while the part is dragged");
    e.board.tracks[0].b = p(21.0, 15.0);
    assert!(!copper.is_for(&e.board.tracks, None, &moved, true), "a track that changed is a change in any case");
    assert!(e.dragged_parts().is_empty(), "nothing is dragged");
    e.drag_part = Some(("R1".into(), p(0.0, 0.0)));
    assert_eq!(e.dragged_parts(), vec!["R1".to_string()]);
}

#[test]
fn a_dragged_part_gets_airwires_to_the_copper_it_left() {
    let mut b = pcb_core::Board::new("t", 40.0, 30.0);
    for (r, x) in [("R1", 10.0), ("R2", 20.0)] {
        b.set_part(pcb_core::Part { refdes: r.into(), value: "1k".into(), footprint: "R_0603".into(), pos: p(x, 15.0), rot: 0, side: pcb_core::Side::Top }).unwrap();
    }
    for pad in &mut b.pads {
        if pad.pin == "1" {
            pad.net = "N".into();
        }
    }
    let (a, c) = (b.pads.iter().find(|q| q.refdes == "R1" && q.pin == "1").unwrap().pos, b.pads.iter().find(|q| q.refdes == "R2" && q.pin == "1").unwrap().pos);
    b.tracks.push(pcb_core::model::Track { side: pcb_core::Side::Top, a, b: c, width: 0.25 });
    let mut e = BoardEditor::default();
    e.board = b;
    e.drag_part = Some(("R1".into(), p(0.0, 0.0)));
    e.board.place_part("R1", p(10.0, 25.0), 0);
    let wires = e.cached_airwires();
    assert_eq!(wires.len(), 1, "the part has left its copper");
    assert_eq!(wires[0].net, "N");
    e.drag_part = None;
    // after the drop the lines of the drag stay until the full answer is in from its thread
    assert_eq!(e.cached_airwires().len(), 1, "the lines of the drag stay at once");
    let t = std::time::Instant::now();
    while e.airwires_pending() && t.elapsed().as_secs() < 10 {
        std::thread::sleep(std::time::Duration::from_millis(5));
        let _ = e.cached_airwires();
    }
    assert!(!e.airwires_pending(), "the full answer came in");
    assert_eq!(e.cached_airwires().len(), 1, "the full answer agrees after the drop");
    assert!(std::rc::Rc::ptr_eq(&e.cached_airwires(), &e.cached_airwires()), "and it is kept");
    // an edit after that is worked out at once
    e.board.tracks.clear();
    assert_eq!(e.cached_airwires().len(), 1);
    assert!(!e.airwires_pending());
}

/// The first frame after a part is picked up, with one display item off at a time (set CCAD_BOARD):
/// `cargo test --release -p app drag_start_cost -- --ignored --nocapture`
#[test]
#[ignore]
fn drag_start_cost() {
    let path = std::env::var("CCAD_BOARD").unwrap_or_else(|_| "../../microohm-meter/mmUser_sync.pcbjson".into());
    let board: pcb_core::Board = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 900.0));
    let variants: [(&str, fn(&mut BoardEditor)); 8] = [
        ("everything (warm-up)", |_| {}),
        ("everything", |_| {}),
        ("no tracks", |e| e.vis.tracks = false),
        ("no zones", |e| e.vis.zones = false),
        ("no airwires", |e| e.vis.airwires = false),
        ("no silk", |e| e.vis.silk = false),
        ("no parts", |e| e.vis.parts = false),
        ("no vias", |e| e.vis.vias = false),
    ];
    for (label, change) in variants {
        let mut e = BoardEditor::default();
        e.board = board.clone();
        e.fit_view(screen);
        let ctx = egui::Context::default();
        let run = |e: &mut BoardEditor| {
            let mut out = ctx.run_ui(egui::RawInput { screen_rect: Some(screen), ..Default::default() }, |ui| {
                e.canvas(ui);
            });
            out.textures_delta.clear();
            let _ = ctx.tessellate(out.shapes, out.pixels_per_point);
        };
        for _ in 0..8 {
            run(&mut e);
        }
        change(&mut e);
        for _ in 0..3 {
            run(&mut e);
        }
        e.drag_part = Some((e.board.parts[e.board.parts.len() / 2].refdes.clone(), Point::new(0.0, 0.0)));
        let t = std::time::Instant::now();
        run(&mut e);
        println!("{label:14} first frame of the drag {:.1} ms", t.elapsed().as_secs_f64() * 1e3);
        let refdes = e.board.parts[e.board.parts.len() / 2].refdes.clone();
        for i in 1..30 {
            e.board.place_part(&refdes, Point::new(e.board.parts.iter().find(|q| q.refdes == refdes).unwrap().pos.x + 0.5 * i as f64, 20.0), 0);
            run(&mut e);
        }
        e.drag_part = None;
        let t = std::time::Instant::now();
        run(&mut e);
        println!("{label:14} frame after the drop {:.1} ms", t.elapsed().as_secs_f64() * 1e3);
    }
}

/// What making the copper and silk caches again costs (the hitch at the start and the end of a drag), on a real board (set CCAD_BOARD):
/// `cargo test --release -p app cache_rebuild_cost -- --ignored --nocapture`
#[test]
#[ignore]
fn cache_rebuild_cost() {
    let path = std::env::var("CCAD_BOARD").unwrap_or_else(|_| "../../microohm-meter/mmUser_sync.pcbjson".into());
    let board: pcb_core::Board = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    let time = |label: &str, f: &mut dyn FnMut()| {
        let t = std::time::Instant::now();
        for _ in 0..5 {
            f();
        }
        println!("{label:28} {:.2} ms", t.elapsed().as_secs_f64() * 1e3 / 5.0);
    };
    time("Covers::of", &mut || {
        let _ = ribbon::Covers::of(&board, true, true);
    });
    let covers = ribbon::Covers::of(&board, true, true);
    time("chains_over (with covers)", &mut || {
        let _ = ribbon::chains_over(&board.tracks, &covers);
    });
    time("chains (no covers)", &mut || {
        let _ = ribbon::chains(&board.tracks);
    });
    time("connectivity", &mut || {
        let _ = pcb_core::drc::connectivity(&board);
    });
    time("ratsnest", &mut || {
        let _ = pcb_core::ratsnest::ratsnest(&board);
    });
    time("open_connections", &mut || {
        let _ = pcb_core::ratsnest::open_connections(&board);
    });
    time("CopperCache::new + lod", &mut || {
        let c = ribbon::CopperCache::new(&board.tracks, None, &covers);
        let _ = c.lod(30.0);
    });
    time("CopperCache::new only", &mut || {
        let _ = ribbon::CopperCache::new(&board.tracks, None, &covers);
    });
    if let Some(f) = pcb_core::smooth::finished(&board) {
        let f = std::rc::Rc::new(f);
        println!("finish on: tracks {} patches {}", f.board.tracks.len(), f.patches.len());
        time("finished: CopperCache::new", &mut || {
            let _ = ribbon::CopperCache::new(&board.tracks, Some(&f), &covers);
        });
        for zoom in [8.0f32, 20.0, 60.0] {
            time(&format!("finished: new + lod at {zoom}"), &mut || {
                let c = ribbon::CopperCache::new(&board.tracks, Some(&f), &covers);
                let _ = c.lod(zoom);
            });
        }
    } else {
        println!("finish off");
    }
    time("SilkCache::new", &mut || {
        let _ = ribbon::SilkCache::new(&board);
    });
}

/// Frame time while one part is dragged on a real board (set CCAD_BOARD, CCAD_PART for the designator): the move, then the frame.
/// `cargo test --release -p app part_drag_frame_cost -- --ignored --nocapture`
#[test]
#[ignore]
fn part_drag_frame_cost() {
    let path = std::env::var("CCAD_BOARD").unwrap_or_else(|_| "../../microohm-meter/mmUser_sync.pcbjson".into());
    let board: pcb_core::Board = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    let mut e = BoardEditor::default();
    e.board = board;
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 900.0));
    e.fit_view(screen);
    let ctx = egui::Context::default();
    let refdes = std::env::var("CCAD_PART").unwrap_or_else(|_| e.board.parts[e.board.parts.len() / 2].refdes.clone());
    let part = e.board.parts.iter().find(|q| q.refdes == refdes).unwrap().clone();
    println!("parts {} tracks {} zones {} dragging {refdes}", e.board.parts.len(), e.board.tracks.len(), e.board.zones.len());
    let run = |e: &mut BoardEditor| {
        let mut out = ctx.run_ui(egui::RawInput { screen_rect: Some(screen), ..Default::default() }, |ui| {
            e.canvas(ui);
        });
        out.textures_delta.clear();
        let _ = ctx.tessellate(out.shapes, out.pixels_per_point);
    };
    for _ in 0..3 {
        run(&mut e);
    }
    let t = std::time::Instant::now();
    for _ in 0..20 {
        run(&mut e);
    }
    println!("still frame avg {:.2} ms", t.elapsed().as_secs_f64() * 1e3 / 20.0);
    let t = std::time::Instant::now();
    e.drag_part = Some((refdes.clone(), Point::new(0.0, 0.0)));
    run(&mut e);
    println!("drag state set, board not moved: {:.1} ms", t.elapsed().as_secs_f64() * 1e3);
    let t = std::time::Instant::now();
    e.board.place_part(&refdes, Point::new(part.pos.x + 0.5, part.pos.y), part.rot);
    run(&mut e);
    println!("first move: {:.1} ms", t.elapsed().as_secs_f64() * 1e3);
    let t = std::time::Instant::now();
    e.board.place_part(&refdes, Point::new(part.pos.x + 1.0, part.pos.y), part.rot);
    run(&mut e);
    println!("second move: {:.1} ms", t.elapsed().as_secs_f64() * 1e3);
    let drag = |e: &mut BoardEditor, label: &str| {
        let (mut mv, mut fr, mut worst) = (0.0f64, 0.0f64, 0.0f64);
        let n = 30;
        for i in 0..n {
            let t = std::time::Instant::now();
            e.board.place_part(&refdes, Point::new(part.pos.x + i as f64 * 0.5, part.pos.y), part.rot);
            let a = t.elapsed().as_secs_f64() * 1e3;
            let t = std::time::Instant::now();
            run(e);
            let b = t.elapsed().as_secs_f64() * 1e3;
            if i < 3 {
                println!("  {label}: frame {i} {:.1} ms", a + b);
            }
            mv += a;
            fr += b;
            worst = worst.max(a + b);
        }
        println!("{label:24} place_part avg {:.2} ms, frame avg {:.2} ms, worst total {:.2} ms", mv / n as f64, fr / n as f64, worst);
    };
    drag(&mut e, "everything");
    e.drag_part = None;
    for k in 0..4 {
        let t = std::time::Instant::now();
        run(&mut e);
        println!("after the drop, frame {k}: {:.1} ms", t.elapsed().as_secs_f64() * 1e3);
    }
    e.drag_part = Some((refdes.clone(), Point::new(0.0, 0.0)));
    e.vis.silk = false;
    drag(&mut e, "no silk");
    e.vis.parts = false;
    drag(&mut e, "no silk, no parts");
    e.vis.airwires = false;
    drag(&mut e, "+ no airwires");
    e.vis.nets = false;
    drag(&mut e, "+ no nets");
    e.vis.zones = false;
    drag(&mut e, "+ no zones");
    e.vis.tracks = false;
    e.vis.vias = false;
    drag(&mut e, "+ no tracks, vias");
}

/// Frame time with the pours shown and hidden, on a real board (set CCAD_BOARD): `cargo test --release -p app zone_frame_cost -- --ignored --nocapture`
#[test]
#[ignore]
fn zone_frame_cost() {
    let path = std::env::var("CCAD_BOARD").unwrap_or_else(|_| "../../microohm-meter/mmUser_sync.pcbjson".into());
    let board: pcb_core::Board = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    let mut e = BoardEditor::default();
    e.board = board;
    e.fit_view(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 900.0)));
    let ctx = egui::Context::default();
    let frame = |e: &mut BoardEditor, label: &str| {
        let (mut worst, mut total) = (0.0f64, 0.0);
        for i in 0..15 {
            let t = std::time::Instant::now();
            let mut out = ctx.run_ui(egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 900.0))), ..Default::default() }, |ui| {
                e.canvas(ui);
            });
            out.textures_delta.clear();
            let n = out.shapes.len();
            let prims = ctx.tessellate(out.shapes, out.pixels_per_point);
            let tris: usize = prims.iter().map(|p| match &p.primitive { egui::epaint::Primitive::Mesh(m) => m.indices.len() / 3, _ => 0 }).sum();
            let dt = t.elapsed().as_secs_f64() * 1000.0;
            if i == 0 {
                println!("  first frame {dt:.1} ms, shapes {n}, triangles {tris}");
            } else {
                worst = worst.max(dt);
                total += dt;
            }
        }
        println!("{label}: avg {:.1} ms, worst {:.1} ms", total / 14.0, worst);
    };
    println!("zones {}", e.board.zones.len());
    e.vis.zones = false;
    frame(&mut e, "zones hidden");
    e.vis.zones = true;
    frame(&mut e, "zones shown");
    // an edit: the first frame after it must not wait for the pours, the new ones come in a moment later
    let key0 = pcb_core::zonefill::geometry_key(&e.board);
    let t0 = e.board.tracks[0].clone();
    e.board.tracks.push(pcb_core::model::Track { a: Point::new(t0.a.x + 0.4, t0.a.y), b: Point::new(t0.a.x + 0.9, t0.a.y), ..t0 });
    assert_ne!(key0, pcb_core::zonefill::geometry_key(&e.board));
    frame(&mut e, "zones shown, after an edit");
    let key = pcb_core::zonefill::geometry_key(&e.board);
    assert_eq!(e.zone_cache.borrow().as_ref().map(|(k, _)| *k), Some(key), "the new pours came in");
    // the same edit with the pours hidden: what is left of the first frame is not the pours
    e.vis.zones = false;
    let t1 = e.board.tracks[1].clone();
    e.board.tracks.push(pcb_core::model::Track { a: Point::new(t1.a.x + 0.4, t1.a.y), b: Point::new(t1.a.x + 0.9, t1.a.y), ..t1 });
    frame(&mut e, "zones hidden, after an edit");
    // the glow of the biggest pour's net under the pointer (drawn every frame while the pointer is on it)
    e.vis.zones = true;
    frame(&mut e, "zones shown, settled");
    let net = e.zone_cache.borrow().as_ref().and_then(|(_, f)| f.iter().max_by_key(|(_, _, sh, _)| sh.iter().map(|s| s.outer.len() + s.holes.iter().map(Vec::len).sum::<usize>()).sum::<usize>()).map(|(_, n, _, _)| n.clone())).unwrap();
    let net = std::env::var("CCAD_GLOW").unwrap_or(net);
    e.hover_net = Some((net.clone(), egui::pos2(700.0, 450.0)));
    println!("glow on {net}");
    let hn = e.hover_net.clone();
    let ctx2 = ctx.clone();
    let (mut worst, mut total) = (0.0f64, 0.0);
    for _ in 0..10 {
        let t = std::time::Instant::now();
        let mut out = ctx2.run_ui(egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 900.0))), ..Default::default() }, |ui| {
            e.hover_net = hn.clone();
            let rect = ui.max_rect();
            let painter = ui.painter().clone();
            e.draw_net_focus(&painter, rect);
        });
        out.textures_delta.clear();
        let n_shapes = out.shapes.len();
        let prims = ctx2.tessellate(out.shapes, out.pixels_per_point);
        let tris: usize = prims.iter().map(|p| match &p.primitive { egui::epaint::Primitive::Mesh(m) => m.indices.len() / 3, _ => 0 }).sum();
        if worst == 0.0 {
            println!("  glow shapes {n_shapes}, triangles {tris}");
        }
        let dt = t.elapsed().as_secs_f64() * 1000.0;
        worst = worst.max(dt);
        total += dt;
    }
    let tn = std::time::Instant::now();
    for i in 0..200 {
        let _ = e.net_under(Point::new(20.0 + i as f64 * 0.3, 40.0));
    }
    println!("net_under x200: {:.1} ms", tn.elapsed().as_secs_f64() * 1e3);
    println!("net glow only: avg {:.1} ms, worst {:.1} ms", total / 10.0, worst);
}

/// Where the triangles and the time of a frame go, by kind of drawing, on a real board (set CCAD_BOARD):
/// `cargo test --release -p app frame_breakdown -- --ignored --nocapture`
#[test]
#[ignore]
fn frame_breakdown() {
    let path = std::env::var("CCAD_BOARD").unwrap_or_else(|_| "../../microohm-meter/mmUser_sync.pcbjson".into());
    let board: pcb_core::Board = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    let mut e = BoardEditor::default();
    e.board = board;
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 900.0));
    e.fit_view(screen);
    let ctx = egui::Context::default();
    println!(
        "tracks {} vias {} pads {} parts {} zones {} silk {} texts {}",
        e.board.tracks.len(),
        e.board.vias.len(),
        e.board.pads.len(),
        e.board.parts.len(),
        e.board.zones.len(),
        e.board.silk.len(),
        e.board.texts.len()
    );
    println!("finish active {}", pcb_core::smooth::finish_active(&e.board));
    if let Some(f) = pcb_core::smooth::finished(&e.board) {
        let pv: usize = f.patches.iter().map(|p| p.outline.len()).sum();
        println!("finished: tracks {} patches {} (patch vertices {pv})", f.board.tracks.len(), f.patches.len());
    }
    // (shapes, triangles, vertices, avg ms over 10 settled frames)
    let measure = |e: &mut BoardEditor| -> (usize, usize, usize, f64) {
        let (mut shapes, mut tris, mut verts, mut total) = (0, 0, 0, 0.0f64);
        for i in 0..14 {
            let t = std::time::Instant::now();
            let mut out = ctx.run_ui(egui::RawInput { screen_rect: Some(screen), ..Default::default() }, |ui| {
                e.canvas(ui);
            });
            out.textures_delta.clear();
            shapes = out.shapes.len();
            let prims = ctx.tessellate(out.shapes, out.pixels_per_point);
            tris = prims.iter().map(|p| match &p.primitive { egui::epaint::Primitive::Mesh(m) => m.indices.len() / 3, _ => 0 }).sum();
            verts = prims.iter().map(|p| match &p.primitive { egui::epaint::Primitive::Mesh(m) => m.vertices.len(), _ => 0 }).sum();
            if i >= 4 {
                total += t.elapsed().as_secs_f64() * 1000.0;
            }
        }
        (shapes, tris, verts, total / 10.0)
    };
    let set = |e: &mut BoardEditor, which: &str| {
        e.vis.top = true;
        e.vis.bottom = true;
        let all = which == "all";
        e.vis.silk = all || which == "silk" || which == "parts+silk";
        e.vis.parts = all || which == "parts" || which == "parts+silk";
        e.vis.airwires = all || which == "airwires";
        e.vis.nets = all || which == "nets";
        e.vis.zones = all || which == "zones";
        e.vis.ruler = false;
        e.vis.tracks = all || which == "tracks";
        e.vis.vias = all || which == "vias";
    };
    // let the pours come in before timing anything
    set(&mut e, "zones");
    for _ in 0..40 {
        measure(&mut e);
        std::thread::sleep(std::time::Duration::from_millis(40));
    }
    // the two halves of a frame: building the shapes (`canvas`), and egui cutting them into triangles
    for which in ["tracks", "zones", "parts+silk", "all"] {
        set(&mut e, which);
        let (mut build, mut cut) = (0.0f64, 0.0f64);
        for i in 0..14 {
            let t = std::time::Instant::now();
            let mut out = ctx.run_ui(egui::RawInput { screen_rect: Some(screen), ..Default::default() }, |ui| {
                e.canvas(ui);
            });
            out.textures_delta.clear();
            let t1 = t.elapsed().as_secs_f64() * 1000.0;
            let t = std::time::Instant::now();
            let _ = ctx.tessellate(out.shapes, out.pixels_per_point);
            if i >= 4 {
                build += t1;
                cut += t.elapsed().as_secs_f64() * 1000.0;
            }
        }
        println!("{which:>9}: building shapes {:.2} ms, egui cutting them up {:.2} ms", build / 10.0, cut / 10.0);
    }
    for which in ["none", "tracks", "vias", "zones", "silk", "parts", "parts+silk", "airwires", "nets", "all"] {
        set(&mut e, which);
        let (s, t, v, ms) = measure(&mut e);
        println!("{which:>9}: shapes {s:>6} triangles {t:>8} vertices {v:>8}  {ms:.1} ms");
    }
    // each of those with only one side shown, to see what the semi-transparent other side costs
    for side in ["top only", "bottom only"] {
        set(&mut e, "tracks");
        e.vis.top = side == "top only";
        e.vis.bottom = side == "bottom only";
        let (s, t, v, ms) = measure(&mut e);
        println!("tracks, {side}: shapes {s} triangles {t} vertices {v}  {ms:.1} ms");
        set(&mut e, "zones");
        e.vis.top = side == "top only";
        e.vis.bottom = side == "bottom only";
        let (s, t, v, ms) = measure(&mut e);
        println!("zones,  {side}: shapes {s} triangles {t} vertices {v}  {ms:.1} ms");
    }
    if let Some(c) = e.silk_cache.borrow().as_ref() {
        let seg = |v: Vec<&ribbon::Chain>| (v.len(), v.iter().map(|c| c.pts.len().saturating_sub(1)).sum::<usize>(), v.iter().filter(|c| c.pts.len() <= 2).count());
        println!("silk (chains, pieces, chains of one piece): plain {:?}, of parts {:?}; silk lines {}, texts {}", seg(c.plain.iter().collect()), seg(c.of_parts().collect()), e.board.silk.len(), e.board.texts.len());
    }
    if let Some(c) = e.copper_cache.borrow().as_ref() {
        let pts: usize = c.chains.iter().map(|ch| ch.pts.len()).sum();
        let one = c.chains.iter().filter(|ch| ch.pts.len() <= 2).count();
        let mut widths: Vec<u64> = c.chains.iter().map(|ch| ch.width.to_bits()).collect();
        widths.sort();
        widths.dedup();
        let lod = c.lod(e.zoom);
        let (lp, lt): (usize, usize) = (lod.chains.iter().map(Vec::len).sum(), lod.patches.iter().map(Vec::len).sum());
        println!("copper: chains {} (with at most 2 points: {one}), points {pts} (at this zoom {lp}), widths {}, patches {} with {lt} triangles at this zoom", c.chains.len(), widths.len(), c.patches.len());
    }
    // the zones' own geometry: how many vertices, and how many belong to holes
    if let Some((_, fills)) = e.zone_cache.borrow().as_ref() {
        let (mut outer, mut holes, mut nholes, mut nshapes, mut tri) = (0, 0, 0, 0, 0);
        for (_, _, shapes, tris) in fills {
            for sh in shapes {
                nshapes += 1;
                outer += sh.outer.len();
                nholes += sh.holes.len();
                holes += sh.holes.iter().map(Vec::len).sum::<usize>();
            }
            tri += tris.iter().map(Vec::len).sum::<usize>();
        }
        println!("zone geometry: shapes {nshapes}, outer vertices {outer}, holes {nholes} with {holes} vertices, fill triangles {tri}");
        let key = pcb_core::zonefill::geometry_key(&e.board);
        let thin = &e.pour_lod(key, fills).outlines;
        let kept: usize = thin.iter().flatten().flatten().map(Vec::len).sum();
        let big = thin.iter().flatten().flatten().filter(|c| c.len() > 200).count();
        println!("zoom {:.1} px/mm, level {}, outline vertices after thinning {kept}, contours over 200 vertices {big}", e.zoom, ribbon::lod_level(e.zoom));
        for tol in [0.003, 0.01, 0.03, 0.1, 0.3] {
            let n: usize = fills.iter().flat_map(|(_, _, shapes, _)| shapes.iter()).flat_map(|sh| std::iter::once(&sh.outer).chain(sh.holes.iter())).map(|c| ribbon::simplify_closed(c, tol).len()).sum();
            println!("  tolerance {tol} mm ({:.2} px): {n} vertices", tol * e.zoom as f64);
        }
        let mut sizes: Vec<usize> = fills.iter().flat_map(|(_, _, shapes, _)| shapes.iter()).flat_map(|sh| sh.holes.iter()).map(Vec::len).collect();
        sizes.sort();
        println!("  hole sizes: min {} median {} p90 {} max {}", sizes[0], sizes[sizes.len() / 2], sizes[sizes.len() * 9 / 10], sizes[sizes.len() - 1]);
    }
}

/// Frame time while the pointer moves, drags a part and routes: `cargo test -p app board_interaction_time -- --ignored --nocapture`
#[test]
#[ignore]
fn board_interaction_time() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
    let mut sch = crate::schematic::SchEditor::default();
    sch.load_path(root.join("mixed_signal.schjson"));
    let mut e = BoardEditor::default();
    e.import_from_schematic(&sch);
    e.board.set_rect_outline(0.0, 0.0, 80.0, 60.0);
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 900.0));
    e.fit_view(screen);
    let ctx = egui::Context::default();
    let frame = |e: &mut BoardEditor, events: Vec<egui::Event>| -> f64 {
        let t = std::time::Instant::now();
        let mut out = ctx.run_ui(egui::RawInput { screen_rect: Some(screen), events, ..Default::default() }, |ui| {
            e.canvas(ui);
        });
        out.textures_delta.clear();
        let _ = ctx.tessellate(out.shapes, out.pixels_per_point);
        t.elapsed().as_secs_f64() * 1000.0
    };
    frame(&mut e, vec![]);
    let t0 = std::time::Instant::now();
    for _ in 0..10 {
        e.rev += 1;
        let _ = e.schematic_diff(&sch).nets;
    }
    println!("schematic_diff when the board changed: {:.1} ms each", t0.elapsed().as_secs_f64() * 100.0);
    let at = |e: &BoardEditor, p: Point| e.to_screen(screen, p);
    let u1 = e.board.pads.iter().find(|p| p.refdes == "U1").map(|p| p.pos).unwrap();
    let u3 = e.board.pads.iter().find(|p| p.refdes == "U3").map(|p| p.pos).unwrap();
    let report = |label: &str, times: Vec<f64>| {
        let avg = times.iter().sum::<f64>() / times.len() as f64;
        let worst = times.iter().cloned().fold(0.0, f64::max);
        println!("{label}: avg {avg:.1} ms, worst {worst:.1} ms");
    };
    // 1: hovering over the board
    let mut t = vec![];
    for i in 0..30 {
        let p = at(&e, Point::new(u1.x + i as f64 * 0.3, u1.y + i as f64 * 0.2));
        t.push(frame(&mut e, vec![egui::Event::PointerMoved(p)]));
    }
    report("hover (select tool)", t);
    // 2: dragging a part
    let start = at(&e, u1);
    let mut t = vec![];
    t.push(frame(&mut e, vec![egui::Event::PointerMoved(start), egui::Event::PointerButton { pos: start, button: egui::PointerButton::Primary, pressed: true, modifiers: Default::default() }]));
    for i in 1..30 {
        let p = start + egui::vec2(i as f32 * 3.0, i as f32 * 2.0);
        t.push(frame(&mut e, vec![egui::Event::PointerMoved(p)]));
    }
    report("drag (select tool)", t);
    let end = start + egui::vec2(90.0, 60.0);
    frame(&mut e, vec![egui::Event::PointerButton { pos: end, button: egui::PointerButton::Primary, pressed: false, modifiers: Default::default() }]);
    // 3: routing with the auto path on
    e.tool = Tool::Track;
    e.auto_route = true;
    e.shove = true;
    let a = at(&e, u1);
    let b = at(&e, u3);
    let click = |p: egui::Pos2, pressed| vec![egui::Event::PointerMoved(p), egui::Event::PointerButton { pos: p, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() }];
    frame(&mut e, click(a, true));
    frame(&mut e, click(a, false));
    let mut t = vec![];
    for i in 1..=30 {
        let p = a + (b - a) * (i as f32 / 30.0);
        t.push(frame(&mut e, vec![egui::Event::PointerMoved(p)]));
    }
    report("routing preview (auto path + shove)", t);
}

#[test]
fn the_first_route_asks_for_the_currents_and_routes_a_heavy_net_wide() {
    let mut e = BoardEditor::default();
    e.board = Board::new("t", 60.0, 40.0);
    for (x, y) in [(10.0, 10.0), (45.0, 25.0)] {
        let mut pad = Pad::new(p(x, y), PadShape::Rect { w: 3.0, h: 3.0 }, None, Side::Top);
        pad.net = "A".into();
        e.board.pads.push(pad);
    }
    e.track_width = 0.25;
    e.grid = 0.5;
    e.autoroute(None);
    // nothing is drawn yet: the editor asked `App` for the schematic's DC currents and will route when they are in
    assert_eq!(e.currents_request, Some(CurrentSource::Dc));
    assert_eq!(e.route_after_currents, Some(None));
    assert!(e.board.tracks.is_empty());
    // App answers: 5 A on net A
    e.currents_request = None;
    e.use_simulated_currents(Ok(vec![("A".into(), 5.0)]), vec![]);
    let net = e.route_after_currents.take().unwrap();
    e.autoroute_now(net.as_deref());
    assert!(pcb_core::ratsnest::ratsnest(&e.board).is_empty(), "{}", e.status);
    assert!(e.board.tracks.iter().all(|t| t.width >= 2.0), "5 A needs a wide track: {:?}", e.board.tracks.iter().map(|t| t.width).collect::<Vec<_>>());
    assert!(e.status.contains("必要な太さ"), "{}", e.status);
    // once currents are declared (or tried), the next route does not ask again
    e.board.tracks.clear();
    e.autoroute(None);
    assert!(e.currents_request.is_none() && !e.board.tracks.is_empty());
}

#[test]
fn a_route_without_a_circuit_goes_ahead_after_one_try() {
    let mut e = BoardEditor::default();
    e.board = Board::new("t", 40.0, 30.0);
    for (x, y) in [(5.0, 5.0), (30.0, 20.0)] {
        let mut pad = Pad::new(p(x, y), PadShape::Rect { w: 1.0, h: 1.0 }, None, Side::Top);
        pad.net = "A".into();
        e.board.pads.push(pad);
    }
    e.autoroute(None);
    assert_eq!(e.currents_request, Some(CurrentSource::Dc));
    // App could not get currents (no solvable circuit): the route is made anyway, and the next press goes straight to it
    e.currents_request = None;
    e.use_simulated_currents(Err("no circuit".into()), vec![]);
    let net = e.route_after_currents.take().unwrap();
    e.autoroute_now(net.as_deref());
    assert!(!e.board.tracks.is_empty());
    e.board.tracks.clear();
    e.autoroute(None);
    assert!(e.currents_request.is_none() && !e.board.tracks.is_empty());
}

/// Drags part `refdes` so that each of its pads is between 2 mm and `max` mm from the pad it should be near (`ends`: own pin, target
/// part, target pin): tries the valid spots (inside the
/// outline, no rule violation) one after another, spread over the ring, and keeps the first one where the fine-grid auto routing of the
/// whole board still leaves nothing open (a learner tries and undoes the same way). Panics if there is none.
fn drag_next_to(e: &mut BoardEditor, refdes: &str, ends: &[(&str, (&str, &str))], max: f64) {
    let pad = |b: &Board, r: &str, p: &str| b.pads.iter().find(|x| x.refdes == r && x.pin == p).map(|x| x.pos).unwrap();
    let dist = |a: Point, c: Point| ((a.x - c.x).powi(2) + (a.y - c.y).powi(2)).sqrt();
    let goal = pad(&e.board, (ends[0].1).0, (ends[0].1).1);
    let rot = e.board.parts.iter().find(|p| p.refdes == refdes).unwrap().rot;
    let base_violations = pcb_core::drc::check(&e.board).len();
    let mut valid = vec![];
    for dx in -9..=9 {
        for dy in -9..=9 {
            let at = Point::new(goal.x + dx as f64, goal.y + dy as f64);
            let mut t = e.board.clone();
            t.place_part(refdes, at, rot);
            let ds: Vec<f64> = ends.iter().map(|(own, tgt)| dist(pad(&t, refdes, own), pad(&t, tgt.0, tgt.1))).collect();
            let fits = ds.iter().all(|d| *d >= 2.0 && *d <= max);
            let inside = t.pads.iter().filter(|p| p.refdes == refdes).all(|p| inside_polygon(&t.outline, p.pos));
            // (the messages of the checks name no part: a spot is clean when the move adds no violation)
            let clean = pcb_core::drc::check(&t).len() <= base_violations;
            if fits && inside && clean {
                valid.push(at);
            }
        }
    }
    assert!(!valid.is_empty(), "no free spot for {refdes} near {ends:?}");
    for at in valid.iter().step_by((valid.len() / 8).max(1)) {
        let mut t = e.board.clone();
        t.place_part(refdes, *at, rot);
        let mut probe = BoardEditor::default();
        probe.board = t.clone();
        probe.grid = 0.1;
        probe.autoroute_now(None);
        if ratsnest(&probe.board).is_empty() {
            e.checkpoint();
            e.board = t;
            return;
        }
    }
    panic!("every spot for {refdes} near {ends:?} makes the board unroutable");
}

/// The placement lesson of the Arduino-compatible board: the auto placement leaves the crystal and the bypass capacitors far from
/// the microcontroller (14 - 16 mm), so two steps are the learner's own; the default grid leaves connections open, a finer one routes them.
#[test]
fn the_arduino_board_lesson_walks_from_import_to_the_order_window() {
    let mut sch = crate::schematic::SchEditor::default();
    assert!(sch.load_sample(BoardEditor::arduino_lesson_circuit()));
    let mut e = BoardEditor::default();
    e.start_arduino_lesson();
    assert_eq!(e.lesson_progress(), 0);
    e.import_from_schematic(&sch);
    assert_eq!(e.lesson_progress(), 1);
    e.autoplace();
    // the auto placement puts the crystal (with its load capacitors) in front of XTAL1 / XTAL2 itself: the step is to check it
    let far = |e: &BoardEditor, a: (&str, &str), b: (&str, &str)| {
        let at = |r: &str, p: &str| e.board.pads.iter().find(|x| x.refdes == r && x.pin == p).map(|x| x.pos).unwrap();
        let (p, q) = (at(a.0, a.1), at(b.0, b.1));
        ((p.x - q.x).powi(2) + (p.y - q.y).powi(2)).sqrt()
    };
    assert!(far(&e, ("Y1", "1"), ("U1", "7")) <= 5.0, "the crystal stands {} mm from XTAL1", far(&e, ("Y1", "1"), ("U1", "7")));
    assert!(far(&e, ("Y1", "3"), ("U1", "8")) <= 9.0, "and {} mm from XTAL2", far(&e, ("Y1", "3"), ("U1", "8")));
    assert_eq!(e.lesson_progress(), 2);
    assert_eq!(e.lesson_progress(), 3, "the crystal is near (one step a frame, as in the app)");
    // the auto placement puts the bypass capacitors by their pins itself (the lesson is to look, and to move one that is still far): the
    // step is done as soon as both are near, however many the learner had to move
    drag_next_to(&mut e, "C3", &[("1", ("U1", "4"))], 5.0);
    assert_eq!(e.lesson_progress(), 4, "the bypass capacitors are near");
    // the default grid (0.5 mm) may leave connections of this dense board open (on the plain auto placement it leaves two); the
    // tracks it did lay then get in the way of a second try, so the learner takes them back (Ctrl+Z) and routes with a finer grid
    e.autoroute_now(None);
    if !ratsnest(&e.board).is_empty() {
        assert_eq!(e.lesson_progress(), 4, "{}", e.status);
        e.undo();
        assert!(e.board.tracks.is_empty(), "Ctrl+Z took the coarse routing back");
        e.grid = 0.1;
        e.autoroute_now(None);
    }
    assert!(ratsnest(&e.board).is_empty(), "{}", e.status);
    assert_eq!(e.lesson_progress(), 5, "{}", e.status);
    e.run_drc();
    assert_eq!(e.lesson_progress(), 6, "{}", e.status);
    e.open_order();
    assert_eq!(e.lesson_progress(), 7);
    assert_eq!(e.finished_board_lesson(), Some("board_arduino"));
}

/// The USB lesson: the two pairs are found by name, routed side by side (D+ first, then D- next to it), the rest is auto-routed.
#[test]
fn the_usb_board_lesson_walks_from_import_to_the_order_window() {
    let mut sch = crate::schematic::SchEditor::default();
    assert!(sch.load_sample(BoardEditor::usb_lesson_circuit()));
    let mut e = BoardEditor::default();
    e.start_usb_lesson();
    assert_eq!(e.lesson_progress(), 0);
    e.import_from_schematic(&sch);
    assert_eq!(e.lesson_progress(), 1);
    e.autoplace();
    assert_eq!(e.lesson_progress(), 2);
    // "名前から探す"
    let found = pcb_core::diffpair::suggest_pairs(&e.board_nets());
    assert_eq!(found.iter().map(|d| d.p.as_str()).collect::<Vec<_>>().len(), 2, "USB_DP/USB_DM and MCU_DP/MCU_DM: {found:?}");
    e.board.diff_pairs.extend(found);
    assert_eq!(e.lesson_progress(), 3);
    // the automatic placement puts the resistors beside each other: the two lines of a pair do not run the same way, so the step
    // that asks for a placement fit for a pair is not done yet (this is what the learner fixes by dragging)
    assert_eq!(e.lesson_progress(), 3, "the auto placement does not fit the pairs");
    e.board.place_part("J1", Point::new(14.0, 6.0), 0);
    e.board.place_part("R2", Point::new(13.0, 11.0), 1);
    e.board.place_part("R1", Point::new(15.0, 11.0), 1);
    e.board.place_part("J2", Point::new(9.9, 19.0), 1);
    e.board.place_part("C1", Point::new(22.0, 12.0), 0);
    assert_eq!(e.lesson_progress(), 4, "D+ and D- can now run side by side");
    for i in 0..e.board.diff_pairs.len() {
        e.route_pair_at(i);
    }
    assert_eq!(e.lesson_progress(), 5, "{}", e.status);
    e.autoroute_now(None);
    assert_eq!(e.lesson_progress(), 6, "{}", e.status);
    // the DRC checks the pairs too: the connector's pads are 2 mm apart, so the lines keep about 1.75 mm between them, far from the
    // 0.2 mm the pair is asked for; the learner either routes them closer by hand or sets the gap the pair really has
    e.run_drc();
    assert!(e.violations.iter().any(|v| v.message.contains("間隔")), "{:?}", e.violations.iter().map(|v| v.message.clone()).collect::<Vec<_>>());
    assert_eq!(e.lesson_progress(), 6, "the DRC is not clean yet");
    for i in 0..e.board.diff_pairs.len() {
        let r = pcb_core::diffpair::pair_report(&e.board, &e.board.diff_pairs[i].clone());
        e.board.diff_pairs[i].gap = r.gap_min.unwrap();
    }
    e.run_drc();
    assert_eq!(e.lesson_progress(), 7, "{:?}", e.violations.iter().map(|v| v.message.clone()).collect::<Vec<_>>());
    e.open_order();
    assert_eq!(e.lesson_progress(), 8);
    assert_eq!(e.finished_board_lesson(), Some("board_usb"));
}

/// Writes the Mega board as far as the autorouter gets (`docs/examples/work_in_progress/`): the parts as the autoplacer puts them, the
/// GND pour, then the auto routing with the 0.1 mm grid. The open nets are left for the learner to route by hand in the board editor.
/// `cargo test -p app write_mega_open_board -- --ignored --nocapture`
#[test]
#[ignore]
fn write_mega_open_board() {
    let text = include_str!("../../../../docs/examples/arduino_mega_usb.schjson");
    let mut sch = crate::schematic::SchEditor::default();
    assert!(sch.load_sample(text));
    let mut e = BoardEditor::default();
    e.import_from_schematic(&sch);
    e.board.name = "arduino_mega_usb".into();
    e.ground_pour();
    e.autoplace();
    e.grid = 0.1;
    e.autoroute_now(None);
    e.run_drc();
    let open = ratsnest(&e.board);
    let mut nets: Vec<String> = open.iter().map(|w| w.net.clone()).collect();
    nets.sort();
    nets.dedup();
    println!("unrouted {} connections in {} nets: {nets:?}; vias {}; drc {}", open.len(), nets.len(), e.board.vias.len(), e.violations.len());
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples/work_in_progress");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("arduino_mega_usb_open.pcbjson"), serde_json::to_string_pretty(&e.board).unwrap()).unwrap();
}

#[test]
fn the_mega_board_lesson_starts_half_routed_and_ticks_when_a_net_is_routed_and_drc_stays_clean() {
    let mut sch = crate::schematic::SchEditor::default();
    assert!(sch.load_sample(BoardEditor::mega_lesson_circuit()));
    let mut e = BoardEditor::default();
    e.adopt(serde_json::from_str(BoardEditor::mega_lesson_board()).unwrap(), None);
    e.start_mega_lesson();
    assert_eq!(e.lesson_progress(), 0);
    // 18 nets are open, but the DRC is clean
    let mut open: Vec<String> = ratsnest(&e.board).iter().map(|w| w.net.clone()).collect();
    open.sort();
    open.dedup();
    assert_eq!(open.len(), 18);
    e.run_drc();
    assert!(e.violations.iter().all(|v| v.message.starts_with("未配線")), "only the open lines are listed: {:?}", e.violations);
    assert!(!e.violations.is_empty(), "the DRC lists the open connections");
    assert_eq!(e.lesson_progress(), 1);
    // the hand work cannot be scripted here (a straight line over the board shorts other nets): stand in for "one net is routed" by taking
    // one open net out of the board, which is what the lesson counts
    let all = ratsnest(&e.board);
    let net = all[0].net.clone();
    e.checkpoint();
    for p in e.board.pads.iter_mut().filter(|p| p.net == net) {
        p.net.clear();
    }
    assert_eq!(e.lesson_progress(), 2, "one net less is open");
    e.run_drc();
    let clean = e.violations.iter().all(|v| v.message.starts_with("未配線"));
    assert_eq!(e.lesson_progress(), if clean { 3 } else { 2 }, "the last step needs a clean DRC after the work ({} violations)", e.violations.len());
    assert_eq!(e.finished_board_lesson().is_some(), clean);
}

/// Currents taken from the simulation open the table of the nets (where they are columns) (not the width panel: that would switch the tool to the wire tool
/// and push the step list below the fold); taken only to route ("未配線を全部つなぐ") they leave nothing open.
#[test]
fn the_currents_open_their_window_and_it_can_be_shut_again() {
    let mut e = BoardEditor::default();
    e.use_simulated_currents(Ok(vec![("GND".into(), 0.1)]), vec![]);
    assert!(e.net_table.open, "the currents are shown in the table of the nets");
    assert_eq!(e.widths_open, None, "and the width panel is left alone");
    e.close_width_panel();
    assert!(!e.net_table.open);
}

/// New parts land beside the outline, so an import that adds parts asks for the view to be fitted (the parts would otherwise sit
/// half under the panel on the right); an import that adds nothing leaves the view alone.
#[test]
fn an_import_that_adds_parts_fits_the_view_to_the_board() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
    let mut sch = crate::schematic::SchEditor::default();
    sch.load_path(root.join("led.schjson"));
    let mut e = BoardEditor::default();
    e.fit_pending = false;
    e.import_from_schematic(&sch);
    assert!(e.fit_pending, "parts were added");
    e.fit_pending = false;
    e.import_from_schematic(&sch);
    assert!(!e.fit_pending, "nothing new: the view stays where the user put it");
}

fn board_with_one_part() -> BoardEditor {
    let mut e = BoardEditor::default();
    e.board.set_part(pcb_core::Part { refdes: "R1".into(), value: "10k".into(), footprint: "R_0805".into(), pos: p(10.0, 10.0), rot: 0, side: pcb_core::Side::Top }).unwrap();
    e
}

/// A part's silkscreen designator can be picked on its own, moved, and put back with Delete (it is not deleted).
#[test]
fn a_designator_is_picked_moved_and_put_back() {
    let mut e = board_with_one_part();
    let at = e.board.texts[0].pos;
    // picking: on the text, but a pad of the part still wins over the text
    assert_eq!(e.hit_test(at), Some(Item::Label(0)));
    assert!(!matches!(e.hit_test(p(10.0, 10.0)), Some(Item::Label(_))), "the part's own pads come first");
    // moving it in a group drag (how the app moves a selection): the text follows by the drag's distance
    let g = GroupDrag { anchor: at, orig: e.board.clone(), items: vec![Item::Label(0)] };
    e.move_group(&g, 3.0, -1.0);
    assert_eq!(e.board.texts[0].pos, p(at.x + 3.0, at.y - 1.0));
    // the same drag again from the same start does not pile up
    e.move_group(&g, 4.0, 0.0);
    assert_eq!(e.board.texts[0].pos, p(at.x + 4.0, at.y));
    assert_eq!(e.board.label_offsets["R1"], p(4.0, 0.0));
    // the part moves: the text keeps its place relative to it
    e.board.place_part("R1", p(20.0, 10.0), 0);
    assert_eq!(e.board.texts[0].pos, p(at.x + 10.0 + 4.0, at.y));
    // Delete puts it back instead of deleting it
    let n = e.board.texts.len();
    e.delete(Item::Label(0));
    assert_eq!(e.board.texts.len(), n);
    assert!(e.board.label_offsets.is_empty() && e.status.contains("元の位置"), "{}", e.status);
}

/// Moving a part and its designator together does not move the text twice.
#[test]
fn a_part_and_its_designator_dragged_together_keep_the_offset() {
    let mut e = board_with_one_part();
    let at = e.board.texts[0].pos;
    e.board.move_label("R1", p(at.x + 2.0, at.y));
    let g = GroupDrag { anchor: p(10.0, 10.0), orig: e.board.clone(), items: vec![Item::Part(0), Item::Label(0)] };
    e.move_group(&g, 5.0, 0.0);
    assert_eq!(e.board.texts[0].pos, p(at.x + 5.0 + 2.0, at.y), "the part carried the text, the offset stayed 2 mm");
    assert_eq!(e.board.label_offsets["R1"], p(2.0, 0.0));
}

fn lx_pair_editor() -> BoardEditor {
    let mut e = BoardEditor::default();
    e.board = pcb_core::Board::new("t", 40.0, 40.0);
    for y in [18.825, 18.175] {
        let mut pd = pcb_core::Pad::new(p(15.05, y), pcb_core::PadShape::Rect { w: 0.85, h: 0.3 }, None, pcb_core::Side::Top);
        (pd.refdes, pd.pin, pd.net) = ("U1".into(), "2".into(), "LX".into());
        e.board.pads.push(pd);
    }
    e.tool = Tool::Track;
    e.trunk_mode = true;
    e
}

/// The trunk tool: two pads, then a place; thin necks and a thick trunk are drawn and the DRC stays clean.
#[test]
fn the_trunk_tool_takes_two_pads_and_a_place_and_draws_necks_and_a_trunk() {
    let mut e = lx_pair_editor();
    e.click(p(15.05, 18.825));
    assert_eq!(e.trunk_pads.len(), 1);
    assert!(e.status.contains("U1"), "{}", e.status);
    e.click(p(15.05, 18.175));
    assert_eq!(e.trunk_pads.len(), 2);
    e.click(p(10.0, 18.5));
    assert!(e.trunk_pads.is_empty(), "{}", e.status);
    assert!(e.board.tracks.len() >= 3, "two necks and the trunk: {}", e.board.tracks.len());
    let widest = e.board.tracks.iter().map(|t| t.width).fold(0.0, f64::max);
    assert!((widest - 0.9).abs() < 1e-9, "the trunk is as wide as the pair: {widest}");
    assert!(pcb_core::drc::check(&e.board).is_empty());
    assert!(e.status.contains("太い幹"), "{}", e.status);
}

/// A bad place or pair says why and changes nothing; a right click drops the pads that were picked.
#[test]
fn the_trunk_tool_refuses_with_a_reason_and_can_be_cancelled() {
    let mut e = lx_pair_editor();
    e.click(p(30.0, 30.0));
    assert!(e.trunk_pads.is_empty() && e.status.contains("パッドをクリック"), "{}", e.status);
    e.click(p(15.05, 18.825));
    e.click(p(15.05, 18.825));
    assert_eq!(e.trunk_pads.len(), 1, "the same pad twice is not a pair");
    e.click(p(15.05, 18.175));
    e.click(p(14.5, 18.5));
    assert!(e.status.contains("近すぎ") && e.board.tracks.is_empty(), "{}", e.status);
    assert_eq!(e.trunk_pads.len(), 2, "still waiting for a place");
    assert!(e.leave_tool());
    assert!(e.trunk_pads.is_empty());
    // another net is not a pair
    let mut pd = pcb_core::Pad::new(p(15.05, 19.475), pcb_core::PadShape::Rect { w: 0.85, h: 0.3 }, None, pcb_core::Side::Top);
    pd.net = "VIN".into();
    e.board.pads.push(pd);
    e.click(p(15.05, 18.825));
    e.click(p(15.05, 19.475));
    assert!(e.status.contains("ネットが違い") && e.trunk_pads.len() == 1, "{}", e.status);
}

/// Trunk mode belongs to the wire tool: it is not a tool of its own, and an ordinary click in the wire tool starts a track.
#[test]
fn trunk_mode_is_part_of_the_wire_tool() {
    let mut e = lx_pair_editor();
    e.trunk_mode = false;
    e.click(p(15.05, 18.825));
    assert!(e.trunk_pads.is_empty() && e.pending.is_some(), "the wire tool starts a track as always");
}

/// The net under the pointer: a pad, a track of the pad's net, and nothing on bare board.
#[test]
fn the_net_under_a_point_is_found_for_pads_and_tracks() {
    let mut e = lx_pair_editor();
    e.tool = Tool::Select;
    e.board.tracks.push(pcb_core::Track { a: p(15.05, 18.825), b: p(10.0, 18.825), width: 0.25, side: pcb_core::Side::Top });
    assert_eq!(e.net_under(p(15.05, 18.175)).as_deref(), Some("LX"), "on a pad");
    assert_eq!(e.net_under(p(12.0, 18.825)).as_deref(), Some("LX"), "on a track that leaves the pad");
    assert_eq!(e.net_under(p(30.0, 30.0)), None, "on bare board");
}

/// What is hidden (a layer, or the tracks) is not marked when selected, and a hidden kind is not shown by the glow either.
#[test]
fn hidden_things_get_no_selection_mark() {
    let mut e = lx_pair_editor();
    e.board.tracks.push(pcb_core::Track { a: p(15.05, 18.825), b: p(10.0, 18.825), width: 0.25, side: pcb_core::Side::Top });
    assert!(e.item_shown(Item::Track(0)));
    e.vis.tracks = false;
    assert!(!e.item_shown(Item::Track(0)));
    e.vis.tracks = true;
    e.vis.top = false;
    assert!(!e.item_shown(Item::Track(0)) && !e.item_shown(Item::Pad(0)));
}

/// While only parts are being moved the pours and the finished tracks are kept (they are slow); a dragged track is not frozen.
#[test]
fn pours_are_kept_while_only_parts_are_dragged() {
    let mut e = lx_pair_editor();
    assert!(!e.moving_parts_only());
    e.drag_part = Some(("U1".into(), p(0.0, 0.0)));
    assert!(e.moving_parts_only());
    e.drag_part = None;
    e.gdrag = Some(GroupDrag { anchor: p(0.0, 0.0), orig: e.board.clone(), items: vec![Item::Part(0)] });
    assert!(e.moving_parts_only());
    e.gdrag = Some(GroupDrag { anchor: p(0.0, 0.0), orig: e.board.clone(), items: vec![Item::Part(0), Item::Track(0)] });
    assert!(!e.moving_parts_only(), "a track in the group would stay where it was");
    assert!(e.moving_group() && e.slow_results_kept(), "the pours are kept while a group with tracks is moved");
    e.gdrag = Some(GroupDrag { anchor: p(0.0, 0.0), orig: e.board.clone(), items: vec![Item::Zone(0)] });
    assert!(!e.slow_results_kept(), "a pour that is moved is worked out again");
}

/// What is far outside the drawing area is left out of the picture; what reaches into it (a wide track) is not.
#[test]
fn near_screen_leaves_out_only_what_is_far_away() {
    let mut e = BoardEditor::default();
    e.zoom = 10.0;
    e.pan = egui::Vec2::new(20.0, 20.0);
    let rect = Rect::from_min_size(Pos2::ZERO, egui::vec2(400.0, 300.0));
    assert!(e.near_screen(rect, &[p(20.0, 20.0)], 0.0), "the middle");
    assert!(!e.near_screen(rect, &[p(200.0, 20.0), p(210.0, 20.0)], 0.5), "far to the right");
    assert!(e.near_screen(rect, &[p(5.0, 20.0), p(60.0, 20.0)], 0.5), "a long track across the view, ends outside");
    assert!(e.near_screen(rect, &[p(40.4, 20.0)], 5.0), "a wide track just outside");
}

/// The "文字を配線からよける" button moves a designator off a track, can be undone, and says so when nothing overlaps.
#[test]
fn the_label_button_moves_a_designator_off_a_track_and_undoes() {
    let mut e = BoardEditor::default();
    e.board = pcb_core::Board::new("t", 40.0, 30.0);
    e.board.set_part(pcb_core::Part { refdes: "R1".into(), value: "1k".into(), footprint: "R_0805".into(), pos: p(20.0, 15.0), rot: 0, side: pcb_core::Side::Top }).unwrap();
    e.avoid_label_overlaps_button();
    assert!(e.status.contains("重なっていません"), "{}", e.status);
    let at = e.board.texts[0].pos;
    e.board.tracks.push(pcb_core::Track { a: p(at.x - 3.0, at.y), b: p(at.x + 3.0, at.y), width: 0.25, side: pcb_core::Side::Top });
    e.avoid_label_overlaps_button();
    assert!(e.status.contains("動かしました"), "{}", e.status);
    assert!(e.board.texts[0].pos != at);
    e.undo();
    assert_eq!(e.board.texts[0].pos, at, "undone");
}

/// A net the schematic did not name is shown with the pins it joins, so it can be found on the sheet.
#[test]
fn an_unnamed_net_is_captioned_with_its_pins() {
    let mut e = lx_pair_editor();
    for pd in e.board.pads.iter_mut() {
        pd.net = "N$1".into();
    }
    let c = e.net_caption("N$1");
    assert!(c.contains("U1-2") && c.contains("回路図で名前のない"), "{c}");
    assert_eq!(e.net_caption("GND"), "GND");
}

/// A route that starts on a net of a class is drawn with the width of the class (and its via); other nets use the tool's width.
#[test]
fn a_route_of_a_classed_net_uses_the_class_width_and_via() {
    let mut e = lx_pair_editor();
    e.tool = Tool::Track;
    e.trunk_mode = false;
    e.track_width = 0.25;
    let a = p(15.05, 18.825);
    let to = p(10.0, 18.825);
    assert!(e.route_segments(a, to).iter().all(|t| (t.width - 0.25).abs() < 1e-9));
    e.board.net_classes.push(pcb_core::NetClass { name: "電源".into(), nets: vec!["LX".into()], track_width: 0.6, clearance: 0.3, via_diameter: 0.9, via_drill: 0.45, impedance: None, finish: Default::default(), role: Default::default(), order: None, no_vias: None, layers: vec![], max_length: 0.0, max_vias: 0, max_neck: 0.0, width_exceptions: vec![], rise_ns: None });
    let segs = e.route_segments(a, to);
    assert!(!segs.is_empty() && segs.iter().all(|t| (t.width - 0.6).abs() < 1e-9), "{segs:?}");
    assert_eq!(e.route_settings(Some("LX")), (0.6, 0.9, 0.45, Some(0.3)));
    assert_eq!(e.route_settings(Some("GND")), (0.25, e.via_dia, e.via_drill, None));
}

/// The window of a net draws without trouble for a net of the board, drops a net that is not there, and a value dragged in the window
/// of a classed net is one undo step.
#[test]
fn the_net_window_draws_and_follows_the_net() {
    let mut e = lx_pair_editor();
    e.board.net_currents.insert("LX".into(), 1.0);
    e.net_win = Some("LX".into());
    let ctx = egui::Context::default();
    let frame = |e: &mut BoardEditor| {
        let mut input = egui::RawInput::default();
        input.screen_rect = Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1200.0, 800.0)));
        let mut out = ctx.run_ui(input, |ui| e.net_window(ui.ctx()));
        out.textures_delta.clear();
    };
    frame(&mut e);
    assert_eq!(e.net_win.as_deref(), Some("LX"));
    e.net_win = Some("NOPE".into());
    frame(&mut e);
    assert!(e.net_win.is_none(), "a net that is not on the board has no window");
    // the classes are put in the board through one undo step while the pointer is down
    let class = pcb_core::NetClass { name: "x".into(), nets: vec!["LX".into()], ..Default::default() };
    let undo = e.undo.len();
    e.commit_classes(vec![class.clone()], true);
    let wider = pcb_core::NetClass { track_width: 0.5, ..class };
    e.commit_classes(vec![wider], true);
    assert_eq!(e.undo.len(), undo + 1, "one step for the whole drag");
    e.commit_classes(e.board.net_classes.clone(), false);
    assert!(!e.drag_edit);
}

/// A value dragged in a panel is one undo step, not one per frame: `checkpoint_once` takes the step at the start and waits for the
/// pointer to go up.
#[test]
fn a_dragged_panel_value_is_one_undo_step() {
    let mut e = lx_pair_editor();
    let before = e.undo.len();
    for _ in 0..30 {
        e.checkpoint_once();
        e.board.finish.radius += 0.01;
    }
    assert_eq!(e.undo.len(), before + 1, "thirty frames of one drag");
    // the pointer went up (the canvas does this every frame): the next drag is a step of its own
    e.drag_edit = false;
    e.checkpoint_once();
    assert_eq!(e.undo.len(), before + 2);
    e.undo();
    e.undo();
    assert!((e.board.finish.radius - pcb_core::Board::new("t", 1.0, 1.0).finish.radius).abs() < 1e-9, "two undos reach the start");
}

/// The net window's width slider does not touch the tracks (or take an undo step) until it is moved, with or without a class.
#[test]
fn the_width_slider_leaves_the_net_alone_until_it_is_moved() {
    let mut e = lx_pair_editor();
    e.board.net_currents.insert("LX".into(), 1.0);
    e.board.tracks.push(pcb_core::Track { a: p(15.05, 18.825), b: p(10.0, 18.825), width: 0.3, side: pcb_core::Side::Top });
    e.net_win = Some("LX".into());
    let ctx = egui::Context::default();
    let undo = e.undo.len();
    for with_class in [false, true] {
        if with_class {
            e.board.net_classes.push(pcb_core::NetClass { name: "x".into(), nets: vec!["LX".into()], track_width: 0.3, ..Default::default() });
        }
        for tab in [0, 0, 1, 1, 2, 3] {
            e.set_net_tab(tab);
            let mut input = egui::RawInput::default();
            input.screen_rect = Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1200.0, 800.0)));
            let mut out = ctx.run_ui(input, |ui| e.net_window(ui.ctx()));
            out.textures_delta.clear();
        }
        assert!((e.board.tracks[0].width - 0.3).abs() < 1e-9, "with_class={with_class}");
    }
    assert_eq!(e.undo.len(), undo, "no step was taken");
}

/// The Via tool puts the via on the net under it (a pad, here), or on the net chosen in its settings, or on none on bare board; a via
/// dropped while routing is of the net being routed.
#[test]
fn a_via_is_placed_for_the_net_under_it_or_the_net_chosen() {
    let mut e = lx_pair_editor();
    e.tool = Tool::Via;
    e.click(p(15.05, 18.825));
    assert_eq!(e.board.vias.last().unwrap().net, "LX", "on a pad of LX, automatically");
    e.click(p(30.0, 30.0));
    assert_eq!(e.board.vias.last().unwrap().net, "", "on bare board there is no net");
    e.via_net = Some("GND".into());
    e.click(p(30.0, 25.0));
    assert_eq!(e.board.vias.last().unwrap().net, "GND", "the net chosen in the settings wins");
    assert!(e.status.contains("GND"), "{}", e.status);
    // while routing
    e.via_net = None;
    e.tool = Tool::Track;
    e.trunk_mode = false;
    e.route_via(p(15.05, 18.825), p(10.0, 18.825));
    assert_eq!(e.board.vias.last().unwrap().net, "LX", "the via of a route is of its net");
}

/// A pad that only the outline of a pour seems to join (the pour is cut apart round it) has an airwire in the editor.
#[test]
fn the_editor_shows_an_airwire_for_a_pad_cut_off_by_its_pour() {
    let mut e = BoardEditor::default();
    e.board = pcb_core::Board::new("t", 40.0, 30.0);
    let pad = |b: &mut pcb_core::Board, x: f64, y: f64, net: &str| {
        let mut p = pcb_core::Pad::new(p(x, y), pcb_core::PadShape::Rect { w: 1.0, h: 1.0 }, None, pcb_core::Side::Top);
        p.net = net.into();
        b.pads.push(p);
    };
    pad(&mut e.board, 30.0, 20.0, "GND");
    pad(&mut e.board, 5.0, 5.0, "GND");
    e.board.zones.push(pcb_core::Zone::new("GND", pcb_core::Side::Top, vec![p(2.0, 2.0), p(38.0, 2.0), p(38.0, 28.0), p(2.0, 28.0)]));
    assert!(e.cached_airwires().is_empty(), "one piece of pour joins both");
    // a closed ring of VIN round the pad at (5, 5)
    let c = [p(2.5, 2.5), p(7.5, 2.5), p(7.5, 7.5), p(2.5, 7.5)];
    for q in c {
        pad(&mut e.board, q.x, q.y, "VIN");
    }
    for i in 0..4 {
        e.board.tracks.push(pcb_core::Track { side: pcb_core::Side::Top, a: c[i], b: c[(i + 1) % 4], width: 0.3 });
    }
    let wires = e.cached_airwires();
    assert!(wires.iter().any(|w| w.net == "GND"), "the cut-off pad has an airwire: {wires:?}");
}

/// A part whose footprint is neither built in nor in the library (a part added to the library folder while the program was running,
/// and the library not read again) is reported with what to do about it, not with the bare "not found".
#[test]
fn a_missing_library_footprint_says_to_reload_the_library() {
    let mut sch = crate::schematic::SchEditor::default();
    let def = part_lib::EXAMPLES.iter().map(|(_, t)| serde_json::from_str::<part_lib::PartDef>(t).unwrap()).find(|d| d.name == "LM358").unwrap();
    sch.sch.add_custom(def.symbol(), &def.default_value(), "NO_SUCH_FOOTPRINT_XYZ", (20, 10), 0);
    let mut e = BoardEditor::default();
    e.import_from_schematic(&sch);
    assert!(e.import_notes.iter().any(|n| n.contains("NO_SUCH_FOOTPRINT_XYZ") && n.contains("再読み込み")), "{:?}", e.import_notes);
}

/// Timing of what runs every frame while a group is moved (a real board: set CCAD_BOARD). `cargo test -p app --release group_move_cost -- --ignored --nocapture`
#[test]
#[ignore]
fn group_move_cost() {
    use std::time::Instant;
    let path = std::env::var("CCAD_BOARD").unwrap_or_else(|_| "../../microohm-meter/mmUser.pcbjson".into());
    let text = std::fs::read_to_string(&path).unwrap();
    let board: pcb_core::Board = serde_json::from_str(&text).unwrap();
    let mut e = BoardEditor::default();
    e.board = board;
    let t = |label: &str, f: &mut dyn FnMut()| {
        let s = Instant::now();
        f();
        eprintln!("{label:32} {:>8.1} ms", s.elapsed().as_secs_f64() * 1e3);
    };
    // a group: everything in the lower left quarter
    let (lo, hi) = (p(0.0, 0.0), p(50.0, 38.0));
    let items = e.items_in_box(lo, hi, false);
    eprintln!("group of {} items", items.len());
    let orig = e.board.clone();
    let g = GroupDrag { anchor: p(0.0, 0.0), orig, items };
    let mut dx = 0.0;
    for step in [0.0f64, 3.0, 12.0] {
        e.move_group(&g, step, 0.0);
        let s = Instant::now();
        let n = pcb_core::smooth::finished(&e.board).map(|_| 1).unwrap_or(0);
        eprintln!("finished after a move of {step:>4} mm: {:>8.1} ms ({n} pieces)", s.elapsed().as_secs_f64() * 1e3);
    }
    t("smooth::finished (before)", &mut || {
        let _ = pcb_core::smooth::finished(&e.board);
    });
    t("move_group", &mut || {
        dx += 0.5;
        e.move_group(&g, dx, 0.0);
    });
    t("geometry_key", &mut || {
        let _ = pcb_core::zonefill::geometry_key(&e.board);
    });
    t("connectivity", &mut || {
        let _ = pcb_core::drc::connectivity(&e.board);
    });
    let conn = pcb_core::drc::connectivity(&e.board);
    t("merged_fills (pours)", &mut || {
        let _ = pcb_core::zonefill::merged_fills(&e.board, &conn);
    });
    t("dropped_islands", &mut || {
        let _ = pcb_core::zonefill::dropped_islands(&e.board, &conn);
    });
    t("ratsnest", &mut || {
        let _ = pcb_core::ratsnest::ratsnest(&e.board);
    });
    t("smooth::finished", &mut || {
        let _ = pcb_core::smooth::finished(&e.board);
    });
    t("thermal_via_checks", &mut || {
        let _ = pcb_core::drc::thermal_via_checks(&e.board);
    });
    t("board.clone()", &mut || {
        let _ = e.board.clone();
    });
}


#[test]
fn each_sheet_of_the_circuit_gets_its_own_colour() {
    let mut e = BoardEditor::default();
    assert!(e.sheet_colors().is_empty(), "a one-sheet circuit has nothing to colour");
    e.board.part_sheets.insert("R1".into(), "電源".into());
    e.board.part_sheets.insert("R2".into(), "制御".into());
    e.board.part_sheets.insert("R3".into(), "制御".into());
    let c = e.sheet_colors();
    assert_eq!(c.len(), 2);
    assert_ne!(c[0].1, c[1].1);
}

/// The answer of the schematic to "入れ替えを回路図に反映": the board forgets the trades of the parts that went into the drawing (and gets them
/// back with undo); an error leaves the board as it is and says why.
#[test]
fn applied_pin_trades_leave_the_board_and_come_back_with_undo() {
    let mut e = BoardEditor::default();
    e.board.pin_map.insert("U1".into(), [("1".to_string(), "3".to_string()), ("3".to_string(), "1".to_string())].into());
    e.board.pin_map.insert("U2".into(), [("1".to_string(), "2".to_string()), ("2".to_string(), "1".to_string())].into());
    e.trades_applied(Err("つながりが変わります".into()));
    assert_eq!(e.board.pin_map.len(), 2);
    assert!(e.status.contains("つながりが変わります"));
    e.trades_applied(Ok(sch_core::BackAnnotation { parts: vec!["U1".into()], moved: 4, ..Default::default() }));
    assert!(!e.board.pin_map.contains_key("U1") && e.board.pin_map.contains_key("U2"));
    assert!(e.status.contains("U1") && e.status.contains('4'), "{}", e.status);
    e.undo();
    assert!(e.board.pin_map.contains_key("U1"), "undo brings the trade back");
}

/// The requirements check is kept until the copper or the rows of the table change (it walks the copper when the table has measures, and
/// the panel asks every frame).
#[test]
fn the_requirements_answer_is_kept_until_the_board_or_the_table_changes() {
    let mut e = BoardEditor::default();
    for (x, name) in [(10.0, "R1"), (20.0, "R2")] {
        let _ = e.board.set_part(pcb_core::Part { refdes: name.into(), value: "1k".into(), footprint: "R_0805".into(), pos: p(x, 10.0), rot: 0, side: Side::Top });
    }
    e.board.keep_apart.push(design_spec::KeepApart { name: "離す".into(), a: vec!["R1".into()], b: vec!["R2".into()], min_dist: 500.0, ..Default::default() });
    let a = e.cached_requirements();
    assert!(std::rc::Rc::ptr_eq(&a, &e.cached_requirements()), "the same answer while nothing changed");
    assert_eq!(a.0.findings.len(), 1, "the two resistors are nearer than 500 mm");
    // a row of the table changes: the answer is worked out again
    e.board.waivers.push(design_spec::Waiver { kind: "apart".into(), name: "離す".into(), note: "x".into(), ..Default::default() });
    let b = e.cached_requirements();
    assert!(!std::rc::Rc::ptr_eq(&a, &b));
    assert_eq!((b.0.findings.len(), b.0.waived.len()), (0, 1), "the finding is accepted now");
}

/// Ctrl+click and Ctrl+rubber band: an object that is selected leaves the selection, one that is not joins it.
#[test]
fn ctrl_adds_an_object_to_the_selection_and_takes_it_out() {
    let mut e = BoardEditor::default();
    for (x, name) in [(10.0, "R1"), (20.0, "R2"), (30.0, "R3")] {
        let _ = e.board.set_part(pcb_core::Part { refdes: name.into(), value: "1k".into(), footprint: "R_0805".into(), pos: p(x, 10.0), rot: 0, side: Side::Top });
    }
    e.set_selection(vec![Item::Part(0)]);
    e.toggle_in_selection(&[Item::Part(1)]);
    assert_eq!(e.selection_items().len(), 2, "R2 joins R1");
    e.toggle_in_selection(&[Item::Part(0), Item::Part(2)]);
    let now = e.selection_items();
    assert!(now.contains(&Item::Part(1)) && now.contains(&Item::Part(2)) && !now.contains(&Item::Part(0)), "R1 leaves, R3 joins: {now:?}");
    e.toggle_in_selection(&[Item::Part(1)]);
    assert_eq!((e.selected, e.multi.len()), (Some(Item::Part(2)), 0), "one left: it is the selected one");
    e.toggle_in_selection(&[Item::Part(2)]);
    assert!(e.selection_items().is_empty());
    // an object the pick filter does not allow does not join
    e.pick.parts = false;
    e.toggle_in_selection(&[Item::Part(0)]);
    assert!(e.selection_items().is_empty());
}

/// A rubber band takes the wiring on the back too (with the work layer on the front and the other side locked); with `box_both_sides` off
/// the lock keeps it out. Moving the group moves the back wiring with the parts.
#[test]
fn a_rubber_band_takes_the_back_wiring_and_the_group_moves_with_it() {
    let mut e = BoardEditor::default();
    let _ = e.board.set_part(pcb_core::Part { refdes: "R1".into(), value: "1k".into(), footprint: "R_0805".into(), pos: p(10.0, 10.0), rot: 0, side: Side::Top });
    e.board.tracks.push(pcb_core::Track { side: Side::Top, a: p(8.0, 14.0), b: p(14.0, 14.0), width: 0.25 });
    e.board.tracks.push(pcb_core::Track { side: Side::Bottom, a: p(8.0, 16.0), b: p(14.0, 16.0), width: 0.25 });
    assert!(e.pick.active_side_only && e.side == Side::Top, "the defaults: front, the other side locked");
    let (a, b) = (p(0.0, 0.0), p(30.0, 30.0));
    let all = e.items_in_box(a, b, false);
    assert!(all.contains(&Item::Track(0)) && all.contains(&Item::Track(1)) && all.contains(&Item::Part(0)), "{all:?}");
    e.box_both_sides = false;
    let front = e.items_in_box(a, b, false);
    assert!(front.contains(&Item::Track(0)) && !front.contains(&Item::Track(1)), "the lock keeps the back out: {front:?}");
    e.box_both_sides = true;
    // the group moves, the back track with it
    let g = GroupDrag { anchor: p(0.0, 0.0), orig: e.board.clone(), items: all };
    e.move_group(&g, 5.0, 2.0);
    let back = &e.board.tracks[1];
    assert!((back.a.x - 13.0).abs() < 1e-6 && (back.a.y - 18.0).abs() < 1e-6, "{:?}", back.a);
}

/// The marks of the lands that are only roughly right follow the library at each import: a part whose land was checked since (the mark
/// taken off its file) is no longer listed, though an older import had written it into the board.
#[test]
fn an_import_forgets_the_marks_of_lands_that_were_checked_since() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
    let mut sch = crate::schematic::SchEditor::default();
    sch.load_path(root.join("arduino_minimal.schjson"));
    let fp = sch.sch.flat().components.iter().find(|c| c.custom.is_some()).map(|c| c.footprint.clone()).expect("a library part");
    let unflagged = !sch.library.iter().any(|d| d.footprint_name() == fp && d.land_unverified);
    assert!(unflagged, "the test needs a part whose land is not marked");
    let mut e = BoardEditor::default();
    e.board.land_unverified.insert(fp.clone(), "STALE".into());
    e.import_from_schematic(&sch);
    assert!(!e.board.land_unverified.contains_key(&fp), "{:?}", e.board.land_unverified);
}

/// Writes every triangle egui would draw for a board to a text file (x1 y1 x2 y2 x3 y3 rgba per line), so they can be drawn as a wireframe: `CCAD_BOARD=... CCAD_TRI_OUT=... cargo test --release -p app dump_triangles -- --ignored --nocapture`
#[test]
#[ignore]
fn dump_triangles() {
    let path = std::env::var("CCAD_BOARD").unwrap_or_else(|_| "../../microohm-meter/mmUser_sync.pcbjson".into());
    let out_path = std::env::var("CCAD_TRI_OUT").unwrap_or_else(|_| "triangles.txt".into());
    let board: pcb_core::Board = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    let mut e = BoardEditor::default();
    e.board = board;
    e.fit_view(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 900.0)));
    let ctx = egui::Context::default();
    let mut text = String::new();
    for i in 0..4 {
        let mut out = ctx.run_ui(egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 900.0))), ..Default::default() }, |ui| {
            e.canvas(ui);
        });
        out.textures_delta.clear();
        let prims = ctx.tessellate(out.shapes, out.pixels_per_point);
        if i < 3 {
            std::thread::sleep(std::time::Duration::from_millis(400));
            continue;
        }
        for p in &prims {
            if let egui::epaint::Primitive::Mesh(m) = &p.primitive {
                for t in m.indices.chunks(3) {
                    let v: Vec<_> = t.iter().map(|&k| m.vertices[k as usize]).collect();
                    let c = v[0].color;
                    text.push_str(&format!("{:.1} {:.1} {:.1} {:.1} {:.1} {:.1} {} {} {}\n", v[0].pos.x, v[0].pos.y, v[1].pos.x, v[1].pos.y, v[2].pos.x, v[2].pos.y, c.r(), c.g(), c.b()));
                }
            }
        }
    }
    println!("triangles {}", text.lines().count());
    std::fs::write(out_path, text).unwrap();
}

/// Triangles per kind of element, found by switching one display item off at a time (set CCAD_BOARD): `cargo test --release -p app triangle_breakdown -- --ignored --nocapture`
#[test]
#[ignore]
fn triangle_breakdown() {
    let path = std::env::var("CCAD_BOARD").unwrap_or_else(|_| "../../microohm-meter/mmUser_sync.pcbjson".into());
    let board: pcb_core::Board = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    let mut e = BoardEditor::default();
    e.board = board;
    e.fit_view(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 900.0)));
    // the app now starts with multisampling on (hard-edged lines); CCAD_FADED=1 measures the old way
    set_multisampled(std::env::var("CCAD_FADED").is_err());
    let ctx = egui::Context::default();
    let count = |e: &mut BoardEditor| -> usize {
        let mut n = 0;
        for i in 0..3 {
            let mut out = ctx.run_ui(egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 900.0))), ..Default::default() }, |ui| {
                e.canvas(ui);
            });
            out.textures_delta.clear();
            let prims = ctx.tessellate(out.shapes, out.pixels_per_point);
            n = prims.iter().map(|p| match &p.primitive { egui::epaint::Primitive::Mesh(m) => m.indices.len() / 3, _ => 0 }).sum();
            if i < 2 {
                std::thread::sleep(std::time::Duration::from_millis(400));
            }
        }
        n
    };
    let all = count(&mut e);
    println!("all on: {all}");
    let base = e.vis;
    type Off = (&'static str, fn(&mut Visible));
    let offs: [Off; 10] = [
        ("silk", |v| v.silk = false),
        ("parts (pads, outlines, designators)", |v| v.parts = false),
        ("airwires", |v| v.airwires = false),
        ("zones (pours)", |v| v.zones = false),
        ("ruler", |v| v.ruler = false),
        ("tracks", |v| v.tracks = false),
        ("vias", |v| v.vias = false),
        ("net names", |v| v.nets = false),
        ("top copper layer", |v| v.top = false),
        ("bottom copper layer", |v| v.bottom = false),
    ];
    for (name, f) in offs {
        e.vis = base;
        f(&mut e.vis);
        let n = count(&mut e);
        println!("{name:40} off: {n:7}  ->  {:7} ({:.1}%)", all as i64 - n as i64, (all as f64 - n as f64) * 100.0 / all as f64);
    }
    e.vis = Visible { top: false, bottom: false, silk: false, parts: false, airwires: false, nets: false, zones: false, ruler: false, tracks: false, vias: false, keepouts: false, dimensions: false, drc_marks: false, inner_hidden: u32::MAX };
    println!("everything off (frame, grid, outline, panels): {}", count(&mut e));
    let grid = e.grid;
    e.grid = 0.0;
    println!("  and the grid off too: {}", count(&mut e));
    e.grid = grid;
}

/// Triangles of the parts, split into pads (by kind), designator texts and the rest of the part silk (set CCAD_BOARD): `cargo test --release -p app part_triangle_breakdown -- --ignored --nocapture`
#[test]
#[ignore]
fn part_triangle_breakdown() {
    use pcb_core::model::PadShape;
    let path = std::env::var("CCAD_BOARD").unwrap_or_else(|_| "../../microohm-meter/mmUser_sync.pcbjson".into());
    let board: pcb_core::Board = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    let mut e = BoardEditor::default();
    e.board = board.clone();
    e.fit_view(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 900.0)));
    set_multisampled(std::env::var("CCAD_FADED").is_err());
    let ctx = egui::Context::default();
    let count = |e: &mut BoardEditor| -> usize {
        let mut n = 0;
        for i in 0..3 {
            let mut out = ctx.run_ui(egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 900.0))), ..Default::default() }, |ui| {
                e.canvas(ui);
            });
            out.textures_delta.clear();
            let prims = ctx.tessellate(out.shapes, out.pixels_per_point);
            n = prims.iter().map(|p| match &p.primitive { egui::epaint::Primitive::Mesh(m) => m.indices.len() / 3, _ => 0 }).sum();
            if i < 2 {
                std::thread::sleep(std::time::Duration::from_millis(400));
            }
        }
        n
    };
    let base_vis = e.vis;
    let with = |e: &mut BoardEditor, b: &pcb_core::Board, parts: bool, silk: bool| {
        e.board = b.clone();
        e.vis = base_vis;
        e.vis.parts = parts;
        e.vis.silk = silk;
        // the tints and marks are boxed round the pads: leave them out so that taking pads away does not take them too
        (e.show_sheets, e.show_req_marks, e.show_req_lines) = (false, false, false);
        count(e)
    };
    let all = with(&mut e, &board, true, true);
    let ps = all;
    let p_nos = with(&mut e, &board, true, false);
    let nop_s = with(&mut e, &board, false, true);
    let nop_nos = with(&mut e, &board, false, false);
    let part_total = all - nop_s;
    let pads_and_copper = p_nos - nop_nos;
    let part_silk = ps - p_nos - (nop_s - nop_nos);
    println!("all {all}; parts {} ({:.1}%): pads+part copper {pads_and_copper}, part silk {part_silk} (rest {})", part_total, part_total as f64 * 100.0 / all as f64, part_total as i64 - pads_and_copper as i64 - part_silk as i64);
    // the designator texts alone
    let mut b = board.clone();
    b.texts.retain(|t| t.refdes.is_empty());
    let no_refdes = with(&mut e, &b, true, true);
    let n_ref = board.texts.iter().filter(|t| !t.refdes.is_empty()).count();
    println!("designator texts: {} triangles, {} texts ({:.0} each)", all - no_refdes, n_ref, (all - no_refdes) as f64 / n_ref.max(1) as f64);
    // the pads, by kind
    let kinds: [(&str, fn(&pcb_core::Pad) -> bool); 5] = [
        ("SMD rect pads", |p| p.drill.is_none() && matches!(p.shape, PadShape::Rect { .. })),
        ("SMD oval pads", |p| p.drill.is_none() && matches!(p.shape, PadShape::Oval { .. })),
        ("SMD round pads", |p| p.drill.is_none() && matches!(p.shape, PadShape::Circle { .. })),
        ("through-hole pads, round", |p| p.drill.is_some() && matches!(p.shape, PadShape::Circle { .. })),
        ("through-hole pads, rect/oval", |p| p.drill.is_some() && !matches!(p.shape, PadShape::Circle { .. })),
    ];
    for (name, f) in kinds {
        let mut b = board.clone();
        let n_pads = b.pads.iter().filter(|p| f(p)).count();
        b.pads.retain(|p| !f(p));
        let n = with(&mut e, &b, true, true);
        println!("{name:32} {:6} triangles, {n_pads:4} pads ({:.1} each)", all as i64 - n as i64, (all as i64 - n as i64) as f64 / n_pads.max(1) as f64);
    }
    for (name, f) in [("sheet tints", (|e: &mut BoardEditor| e.show_sheets = false) as fn(&mut BoardEditor)), ("requirement marks", |e| e.show_req_marks = false), ("requirement lines", |e| e.show_req_lines = false)] {
        e.board = board.clone();
        e.vis = base_vis;
        // with the pours out the counts of one run are the same every time (what changes from frame to frame is in `triangle_settling`)
        e.vis.zones = false;
        e.show_sheets = true;
        e.show_req_marks = true;
        e.show_req_lines = true;
        let on = count(&mut e);
        f(&mut e);
        let n = count(&mut e);
        println!("{name:32} {:6} triangles (of {on} with all three on)", on as i64 - n as i64);
    }
    println!("board: {} parts, {} pads, {} silk lines, {} texts", board.parts.len(), board.pads.len(), board.silk.len(), board.texts.len());
}

/// How many sheet boxes and requirement marks are drawn on a real board (set CCAD_BOARD): `cargo test --release -p app overlay_counts -- --ignored --nocapture`
#[test]
#[ignore]
fn overlay_counts() {
    let path = std::env::var("CCAD_BOARD").unwrap_or_else(|_| "../../microohm-meter/mmUser_sync.pcbjson".into());
    let board: pcb_core::Board = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    let mut e = BoardEditor::default();
    e.board = board;
    let marks = pcb_core::requirements::marks(&e.board);
    let answer = e.cached_requirements();
    let segs: usize = answer.1.iter().flat_map(|m| m.ways.iter()).map(|w| w.len().saturating_sub(1)).sum();
    println!("sheet boxes {} (sheets {}), groups {}, bypass {}, apart {}, measured {} with {} ways / {segs} segments", e.board.part_sheets.len(), e.sheet_colors().len(), marks.groups.len(), marks.bypass.len(), marks.apart.len(), answer.1.len(), answer.1.iter().map(|m| m.ways.len()).sum::<usize>());
}

/// The triangle count frame by frame after the board changed, to see the pours and the finish come in from their threads (set CCAD_BOARD): `cargo test --release -p app triangle_settling -- --ignored --nocapture`
#[test]
#[ignore]
fn triangle_settling() {
    let path = std::env::var("CCAD_BOARD").unwrap_or_else(|_| "../../microohm-meter/mmUser_sync.pcbjson".into());
    let board: pcb_core::Board = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    println!("finish active: {}", pcb_core::smooth::finish_active(&board));
    let mut e = BoardEditor::default();
    e.board = board;
    // CCAD_NOZONES=1 leaves the pours out, CCAD_NOFINISH=1 draws the plain tracks
    e.vis.zones = std::env::var("CCAD_NOZONES").is_err();
    // CCAD_OFF=silk,parts,tracks,vias,airwires,nets,ruler,tracks switches display items off
    for k in std::env::var("CCAD_OFF").unwrap_or_default().split(',') {
        match k {
            "silk" => e.vis.silk = false,
            "parts" => e.vis.parts = false,
            "tracks" => e.vis.tracks = false,
            "vias" => e.vis.vias = false,
            "airwires" => e.vis.airwires = false,
            "nets" => e.vis.nets = false,
            "ruler" => e.vis.ruler = false,
            _ => {}
        }
    }
    if std::env::var("CCAD_NOFINISH").is_ok() {
        let f = e.board.finish;
        e.board.finish = pcb_core::smooth::Finish { corners: false, tapers: false, forks: false, slots: false, ..f };
        for c in &mut e.board.net_classes {
            c.finish = pcb_core::smooth::FinishOverride::off();
        }
        println!("finish active after switching it off: {}", pcb_core::smooth::finish_active(&e.board));
    }
    e.fit_view(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 900.0)));
    let ctx = egui::Context::default();
    let frame = |e: &mut BoardEditor| -> usize {
        let mut out = ctx.run_ui(egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 900.0))), ..Default::default() }, |ui| {
            e.canvas(ui);
        });
        out.textures_delta.clear();
        let prims = ctx.tessellate(out.shapes, out.pixels_per_point);
        prims.iter().map(|p| match &p.primitive { egui::epaint::Primitive::Mesh(m) => m.indices.len() / 3, _ => 0 }).sum()
    };
    let t = std::time::Instant::now();
    let first = frame(&mut e);
    println!("first frame (everything made on the spot): {first} in {:?}", t.elapsed());
    for _ in 0..6 {
        std::thread::sleep(std::time::Duration::from_millis(100));
        frame(&mut e);
    }
    println!("settled: {}", frame(&mut e));
    // a small edit, like the one the other tests make
    let t0 = e.board.tracks[0].clone();
    e.board.tracks.push(pcb_core::model::Track { a: Point::new(t0.a.x + 0.4, t0.a.y), b: Point::new(t0.a.x + 0.9, t0.a.y), ..t0 });
    let t = std::time::Instant::now();
    for i in 0..14 {
        let n = frame(&mut e);
        println!("  after the edit, frame {i:2} at {:5.0} ms: {n}", t.elapsed().as_secs_f64() * 1000.0);
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
}

/// Triangles of the copper (tracks as the finish makes them), split into straight pieces, bends and curves, caps and patches (set CCAD_BOARD): `cargo test --release -p app track_triangle_split -- --ignored --nocapture`
#[test]
#[ignore]
fn track_triangle_split() {
    let path = std::env::var("CCAD_BOARD").unwrap_or_else(|_| "../../microohm-meter/mmUser_sync.pcbjson".into());
    let board: pcb_core::Board = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    let mut e = BoardEditor::default();
    e.board = board;
    let view = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 900.0));
    e.fit_view(view);
    let finished = e.finished();
    let tracks = finished.as_ref().map_or(e.board.tracks.as_slice(), |f| f.board.tracks.as_slice());
    println!("tracks drawn from: {} ({} pieces, plain board has {})", if finished.is_some() { "the finish" } else { "the plain tracks" }, tracks.len(), e.board.tracks.len());
    let copper = ribbon::CopperCache::new(tracks, finished.as_ref(), &ribbon::Covers::of(&e.board, true, true));
    let lod = copper.lod(e.zoom);
    // a turn of more than this between two pieces makes both of them part of a curve
    let bend = 1.0f32.to_radians();
    let (mut straight, mut curved, mut caps, mut chains, mut seg_s, mut seg_c) = (0usize, 0usize, 0usize, 0usize, 0usize, 0usize);
    let mut by_len: [(usize, usize); 3] = [(0, 0); 3]; // curved pieces: (count, triangles) for < 3 px, < 12 px, longer
    let mut total_mesh = 0usize;
    for (ch, pts) in copper.chains.iter().zip(&lod.chains) {
        let (lo, hi) = (e.to_screen(view, ch.lo), e.to_screen(view, ch.hi));
        if !ribbon::on_screen(view, lo, hi, ch.width as f32 * e.zoom / 2.0 + 4.0) {
            continue;
        }
        let p: Vec<egui::Pos2> = pts.iter().map(|q| e.to_screen(view, *q)).collect();
        let mut mesh = egui::Mesh::default();
        ribbon::add_capped_chain(&mut mesh, &p, ch.width as f32 * e.zoom, egui::Color32::RED, (ch.cap_start, ch.cap_end));
        let n = mesh.indices.len() / 3;
        total_mesh += n;
        chains += 1;
        // the pieces of the chain as add_chain sees them (points that lie on each other are one)
        let mut q: Vec<egui::Pos2> = vec![];
        for &s in &p {
            if q.last().is_none_or(|l| (*l - s).length() > 1e-3) {
                q.push(s);
            }
        }
        if q.len() < 2 {
            caps += n;
            continue;
        }
        let dirs: Vec<egui::Vec2> = q.windows(2).map(|w| (w[1] - w[0]).normalized()).collect();
        let turn = |i: usize| -> f32 { dirs[i].dot(dirs[i + 1]).clamp(-1.0, 1.0).acos() };
        let mut chain_pieces = 0;
        for i in 0..dirs.len() {
            let curve = (i > 0 && turn(i - 1) > bend) || (i + 1 < dirs.len() && turn(i) > bend);
            chain_pieces += 1;
            let len = (q[i + 1] - q[i]).length();
            if curve {
                curved += 6;
                seg_c += 1;
                let k = if len < 3.0 { 0 } else if len < 12.0 { 1 } else { 2 };
                by_len[k].0 += 1;
                by_len[k].1 += 6;
            } else {
                straight += 6;
                seg_s += 1;
            }
        }
        caps += n - chain_pieces * 6;
    }
    let mut patch_tris = 0;
    let mut patches = 0;
    for (patch, tris) in copper.patches.iter().zip(&lod.patches) {
        if ribbon::on_screen(view, e.to_screen(view, patch.lo), e.to_screen(view, patch.hi), 4.0) {
            patch_tris += tris.len();
            patches += 1;
        }
    }
    println!("zoom {:.1} px/mm; chains on screen {chains}; mesh of the chains {total_mesh} triangles", e.zoom);
    println!("straight pieces: {seg_s} pieces, {straight} triangles");
    println!("curved/bent pieces: {seg_c} pieces, {curved} triangles");
    for (name, (n, t)) in ["  shorter than 3 px", "  3 to 12 px", "  12 px and longer"].iter().zip(by_len) {
        println!("{name}: {n} pieces, {t} triangles");
    }
    println!("round caps: {caps} triangles");
    println!("patches (polygons of the finish): {patches} patches, {patch_tris} triangles");
    println!("all: {}", total_mesh + patch_tris);
}

/// Where the chain ends that still have a cap lie: on a pad, on a via or free (set CCAD_BOARD): `cargo test --release -p app cap_ends -- --ignored --nocapture`
#[test]
#[ignore]
fn cap_ends() {
    let path = std::env::var("CCAD_BOARD").unwrap_or_else(|_| "../../microohm-meter/mmUser_sync.pcbjson".into());
    let board: pcb_core::Board = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    let mut e = BoardEditor::default();
    e.board = board;
    e.fit_view(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 900.0)));
    let finished = e.finished();
    let tracks = finished.as_ref().map_or(e.board.tracks.as_slice(), |f| f.board.tracks.as_slice());
    let copper = ribbon::CopperCache::new(tracks, finished.as_ref(), &ribbon::Covers::of(&e.board, true, true));
    let (mut on_pad, mut on_via, mut free, mut total, mut none) = (0, 0, 0, 0, 0);
    // of the ones elsewhere: the end is inside a pad but the disc does not fit / near a pad / on or near other copper / alone
    let (mut in_pad_big, mut near_pad, mut near_copper, mut alone) = (0, 0, 0, 0);
    let mut widths: std::collections::BTreeMap<String, usize> = Default::default();
    let mut joint2: std::collections::BTreeMap<String, usize> = Default::default();
    let mut joint_other: std::collections::BTreeMap<String, usize> = Default::default();
    let mut wide_free = 0;
    for c in &copper.chains {
        for (cap, p) in [(c.cap_start, c.pts[0]), (c.cap_end, c.pts[c.pts.len() - 1])] {
            if !cap {
                none += 1;
                continue;
            }
            total += 1;
            let r = c.width / 2.0;
            let pad = e.board.pads.iter().any(|q| {
                let (w, h) = q.shape.size();
                (q.drill.is_some() || q.side == c.side) && (p.x - q.pos.x).abs() + r <= w / 2.0 + 1e-6 && (p.y - q.pos.y).abs() + r <= h / 2.0 + 1e-6
            });
            let via = e.board.vias.iter().any(|v| p.dist(v.pos) + r <= v.diameter / 2.0 + 1e-6);
            if pad {
                on_pad += 1;
            } else if via {
                on_via += 1;
            } else {
                let inside = e.board.pads.iter().any(|q| {
                    let (w, h) = q.shape.size();
                    (q.drill.is_some() || q.side == c.side) && (p.x - q.pos.x).abs() <= w / 2.0 && (p.y - q.pos.y).abs() <= h / 2.0
                });
                let near = e.board.pads.iter().any(|q| {
                    let (w, h) = q.shape.size();
                    (q.drill.is_some() || q.side == c.side) && (p.x - q.pos.x).abs() <= w / 2.0 + c.width && (p.y - q.pos.y).abs() <= h / 2.0 + c.width
                });
                let other = copper.chains.iter().any(|o| {
                    o.side == c.side && !std::ptr::eq(o, c) && o.pts.windows(2).any(|w| {
                        let (dx, dy) = (w[1].x - w[0].x, w[1].y - w[0].y);
                        let l2 = (dx * dx + dy * dy).max(1e-18);
                        let t = (((p.x - w[0].x) * dx + (p.y - w[0].y) * dy) / l2).clamp(0.0, 1.0);
                        p.dist(Point::new(w[0].x + dx * t, w[0].y + dy * t)) <= (o.width + c.width) / 2.0 + 1e-6
                    })
                });
                // what else ends at this point (same layer), and how far the chains turn there
                let mates: Vec<&ribbon::Chain> = copper.chains.iter().filter(|o| o.side == c.side && !std::ptr::eq(*o, c) && (o.pts[0].dist(p) < 1e-3 || o.pts[o.pts.len() - 1].dist(p) < 1e-3)).collect();
                if !inside && !near && mates.len() == 1 {
                    let dir = |ch: &ribbon::Chain| -> (f64, f64) {
                        let (a, b) = if ch.pts[0].dist(p) < 1e-3 { (ch.pts[0], ch.pts[1]) } else { (ch.pts[ch.pts.len() - 1], ch.pts[ch.pts.len() - 2]) };
                        let l = a.dist(b).max(1e-12);
                        ((b.x - a.x) / l, (b.y - a.y) / l)
                    };
                    let (d0, d1) = (dir(c), dir(mates[0]));
                    // the angle between the two ways out of the joint: 180 degrees is a straight line on
                    let ang = (d0.0 * d1.0 + d0.1 * d1.1).clamp(-1.0, 1.0).acos().to_degrees();
                    let k = if ang > 160.0 { "straight on (turn < 20)" } else if ang > 135.0 { "turn 20-45" } else if ang > 90.0 { "turn 45-90" } else { "turn > 90" };
                    *joint2.entry(k.to_string()).or_default() += 1;
                } else if !inside && !near {
                    *joint_other.entry(format!("{} mates", mates.len())).or_default() += 1;
                }
                if inside {
                    in_pad_big += 1;
                } else if near {
                    near_pad += 1;
                } else if other {
                    near_copper += 1;
                } else {
                    alone += 1;
                }
                *widths.entry(format!("{:.2} mm", c.width)).or_default() += 1;
                free += 1;
                if c.width * e.zoom as f64 >= 2.5 {
                    wide_free += 1;
                }
            }
        }
    }
    println!("elsewhere: inside a pad but the disc does not fit {in_pad_big}; just outside a pad {near_pad}; touching other copper {near_copper}; alone {alone}");
    let _ = widths;
    println!("not at a pad, one other chain end here: {joint2:?}; otherwise: {joint_other:?}");
    println!("ends without a cap {none}; with a cap {total}: inside a pad {on_pad}, inside a via {on_via}, elsewhere {free} (wide enough to be round: {wide_free})");
}

/// What the chain mesh would cost with a coarser thinning of the points and with other strips (set CCAD_BOARD): `cargo test --release -p app chain_mesh_options -- --ignored --nocapture`
#[test]
#[ignore]
fn chain_mesh_options() {
    let path = std::env::var("CCAD_BOARD").unwrap_or_else(|_| "../../microohm-meter/mmUser_sync.pcbjson".into());
    let board: pcb_core::Board = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    let mut e = BoardEditor::default();
    e.board = board;
    let view = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 900.0));
    e.fit_view(view);
    let finished = e.finished();
    let tracks = finished.as_ref().map_or(e.board.tracks.as_slice(), |f| f.board.tracks.as_slice());
    let copper = ribbon::CopperCache::new(tracks, finished.as_ref(), &ribbon::Covers::of(&e.board, true, true));
    println!("zoom {:.1} px/mm, {} chains, {} tracks in them", e.zoom, copper.chains.len(), tracks.len());
    // thinning at a quarter pixel (now), half a pixel, a pixel
    for (name, scale) in [("quarter pixel (now)", 1.0f32), ("half a pixel", 0.5), ("one pixel", 0.25)] {
        let lod = copper.lod(e.zoom * scale);
        let (mut tris, mut segs, mut pts_in) = (0usize, 0usize, 0usize);
        let mut by_width = [0usize; 4]; // segments: < 1.5 px, < 2.5 px, < 5 px, wider
        for (ch, pts) in copper.chains.iter().zip(&lod.chains) {
            let (lo, hi) = (e.to_screen(view, ch.lo), e.to_screen(view, ch.hi));
            if !ribbon::on_screen(view, lo, hi, ch.width as f32 * e.zoom / 2.0 + 4.0) {
                continue;
            }
            let p: Vec<egui::Pos2> = pts.iter().map(|q| e.to_screen(view, *q)).collect();
            let mut mesh = egui::Mesh::default();
            ribbon::add_capped_chain(&mut mesh, &p, ch.width as f32 * e.zoom, egui::Color32::RED, (ch.cap_start, ch.cap_end));
            tris += mesh.indices.len() / 3;
            segs += p.len().saturating_sub(1);
            pts_in += p.len();
            let wpx = ch.width as f32 * e.zoom;
            by_width[if wpx < 1.5 { 0 } else if wpx < 2.5 { 1 } else if wpx < 5.0 { 2 } else { 3 }] += p.len().saturating_sub(1);
        }
        println!("{name:22}: {tris:6} triangles, {segs} segments, {pts_in} points; segments by width (<1.5 px, <2.5, <5, wider): {by_width:?}");
    }
    // the same segments as flat quads (2 triangles) and as the strip now (6)
    let lod = copper.lod(e.zoom);
    let segs: usize = copper.chains.iter().zip(&lod.chains).filter(|(ch, _)| {
        let (lo, hi) = (e.to_screen(view, ch.lo), e.to_screen(view, ch.hi));
        ribbon::on_screen(view, lo, hi, ch.width as f32 * e.zoom / 2.0 + 4.0)
    }).map(|(_, p)| p.len().saturating_sub(1)).sum();
    println!("segments now {segs}: as they are 6 triangles each = {}, as plain quads 2 each = {}, with one fade edge 4 each = {}", segs * 6, segs * 2, segs * 4);
}

/// Where to look at the copper zoomed in: the chain with the most corners and a long diagonal piece (set CCAD_BOARD): `cargo test --release -p app view_spots -- --ignored --nocapture`
#[test]
#[ignore]
fn view_spots() {
    let path = std::env::var("CCAD_BOARD").unwrap_or_else(|_| "../../microohm-meter/mmUser_sync.pcbjson".into());
    let board: pcb_core::Board = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    let mut e = BoardEditor::default();
    e.board = board;
    let finished = e.finished();
    let tracks = finished.as_ref().map_or(e.board.tracks.as_slice(), |f| f.board.tracks.as_slice());
    let copper = ribbon::CopperCache::new(tracks, finished.as_ref(), &ribbon::Covers::of(&e.board, true, true));
    let mut by_pts: Vec<&ribbon::Chain> = copper.chains.iter().collect();
    by_pts.sort_by_key(|c| std::cmp::Reverse(c.pts.len()));
    for c in by_pts.iter().take(3) {
        println!("many corners: {} points, width {:.2}, centre ({:.1}, {:.1})", c.pts.len(), c.width, (c.lo.x + c.hi.x) / 2.0, (c.lo.y + c.hi.y) / 2.0);
    }
    let diag = copper.chains.iter().flat_map(|c| c.pts.windows(2).map(move |w| (c.width, w[0], w[1]))).filter(|(_, a, b)| {
        let (dx, dy) = ((b.x - a.x).abs(), (b.y - a.y).abs());
        dx > 0.3 && dy > 0.3 && (dx / dy - 1.0).abs() < 0.15
    }).max_by(|a, b| a.1.dist(a.2).total_cmp(&b.1.dist(b.2)));
    if let Some((w, a, b)) = diag {
        println!("diagonal piece: width {w:.2}, length {:.1}, centre ({:.1}, {:.1})", a.dist(b), (a.x + b.x) / 2.0, (a.y + b.y) / 2.0);
    }
}

/// Triangles and CPU time of a frame with the faded edges and with the hard ones used with multisampling (set CCAD_BOARD): `cargo test --release -p app plain_strips_frame_cost -- --ignored --nocapture`
#[test]
#[ignore]
fn plain_strips_frame_cost() {
    let path = std::env::var("CCAD_BOARD").unwrap_or_else(|_| "../../microohm-meter/mmUser_sync.pcbjson".into());
    let board: pcb_core::Board = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    let mut e = BoardEditor::default();
    e.board = board;
    e.fit_view(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 900.0)));
    let ctx = egui::Context::default();
    for plain in [false, true, false, true] {
        set_multisampled(plain);
        // the first frames make the caches and the threads' answers
        let run = |e: &mut BoardEditor| {
            let t = std::time::Instant::now();
            let mut out = ctx.run_ui(egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 900.0))), ..Default::default() }, |ui| {
                e.canvas(ui);
            });
            out.textures_delta.clear();
            let prims = ctx.tessellate(out.shapes, out.pixels_per_point);
            let tris: usize = prims.iter().map(|p| match &p.primitive { egui::epaint::Primitive::Mesh(m) => m.indices.len() / 3, _ => 0 }).sum();
            (tris, t.elapsed().as_secs_f64() * 1000.0)
        };
        for _ in 0..3 {
            run(&mut e);
            std::thread::sleep(std::time::Duration::from_millis(400));
        }
        let (mut tris, mut total, mut worst) = (0, 0.0, 0.0f64);
        for _ in 0..30 {
            let (n, ms) = run(&mut e);
            tris = n;
            total += ms;
            worst = worst.max(ms);
        }
        println!("{}: {tris} triangles, CPU (draw + tessellate) avg {:.2} ms, worst {:.2} ms", if plain { "hard edges (MSAA)" } else { "faded edges     " }, total / 30.0, worst);
    }
    set_multisampled(false);
}

/// Where the triangles of the pours go: fills, outlines, holes (set CCAD_BOARD): `cargo test --release -p app pour_triangle_split -- --ignored --nocapture`
#[test]
#[ignore]
fn pour_triangle_split() {
    let path = std::env::var("CCAD_BOARD").unwrap_or_else(|_| "../../microohm-meter/mmUser_sync.pcbjson".into());
    let board: pcb_core::Board = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    let mut e = BoardEditor::default();
    e.board = board;
    let view = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 900.0));
    e.fit_view(view);
    let ctx = egui::Context::default();
    let mut out = ctx.run_ui(egui::RawInput { screen_rect: Some(view), ..Default::default() }, |ui| e.canvas(ui));
    out.textures_delta.clear();
    let cache = e.zone_cache.borrow();
    let (key, fills) = cache.as_ref().expect("pours made");
    let lod = e.pour_lod(*key, fills);
    let outlines = &lod.outlines;
    let area = view.expand(4.0);
    let (mut shapes, mut holes, mut fill_tris, mut fill_drawn, mut sliver_tris) = (0, 0, 0usize, 0usize, 0usize);
    let (mut ring_segs, mut rings_drawn, mut ring_small_skipped) = (0usize, 0usize, 0usize);
    let mut hole_sizes = [0usize; 4]; // hole outlines by corner count: <= 8, <= 16, <= 32, more
    let mut by_pour: Vec<(String, usize, usize, usize)> = vec![];
    for (fi, (side, net, shs, tris)) in fills.iter().enumerate() {
        let (mut t_all, mut t_drawn, mut segs) = (0usize, 0usize, 0usize);
        for (si, (sh, ts)) in shs.iter().zip(tris).enumerate() {
            shapes += 1;
            holes += sh.holes.len();
            t_all += ts.len();
            for t in ts {
                let s = [e.to_screen(view, t[0]), e.to_screen(view, t[1]), e.to_screen(view, t[2])];
                let r = egui::Rect::from_points(&s);
                if r.intersects(area) {
                    t_drawn += 1;
                    fill_drawn += 1;
                    // a triangle thinner than a pixel adds nothing to the picture
                    let a2 = ((s[1].x - s[0].x) * (s[2].y - s[0].y) - (s[2].x - s[0].x) * (s[1].y - s[0].y)).abs();
                    if a2 < 1.0 {
                        sliver_tris += 1;
                    }
                }
            }
            for (k, contour) in outlines[fi][si].iter().enumerate() {
                let pts: Vec<egui::Pos2> = contour.iter().map(|p| e.to_screen(view, *p)).collect();
                let bb = egui::Rect::from_points(&pts);
                if !bb.intersects(area) {
                    continue;
                }
                if k > 0 && bb.width().max(bb.height()) < 3.0 {
                    ring_small_skipped += 1;
                    continue;
                }
                rings_drawn += 1;
                segs += pts.len();
                if k > 0 {
                    hole_sizes[if pts.len() <= 8 { 0 } else if pts.len() <= 16 { 1 } else if pts.len() <= 32 { 2 } else { 3 }] += 1;
                }
            }
        }
        ring_segs += segs;
        fill_tris += t_all;
        by_pour.push((format!("{net} {side:?}"), t_all, t_drawn, segs));
    }
    println!("pours {}, shapes {shapes}, holes {holes}", fills.len());
    println!("fill triangles: {fill_tris} made, {fill_drawn} drawn (of those under 1 px^2: {sliver_tris})");
    println!("outlines: {rings_drawn} drawn, {ring_segs} pieces = {} triangles; {ring_small_skipped} small holes skipped; hole outlines by corners (<=8, <=16, <=32, more): {hole_sizes:?}", ring_segs * 2);
    by_pour.sort_by_key(|p| std::cmp::Reverse(p.2));
    for (n, all, drawn, segs) in by_pour.iter().take(6) {
        println!("  {n:14} fill {all} (drawn {drawn}), outline pieces {segs}");
    }
}

/// What thinning the corners of the pours' shapes more would save, for the fills and for the outlines (set CCAD_BOARD): `cargo test --release -p app pour_thinning -- --ignored --nocapture`
#[test]
#[ignore]
fn pour_thinning() {
    let path = std::env::var("CCAD_BOARD").unwrap_or_else(|_| "../../microohm-meter/mmUser_sync.pcbjson".into());
    let board: pcb_core::Board = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    let mut e = BoardEditor::default();
    e.board = board;
    let view = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 900.0));
    e.fit_view(view);
    let ctx = egui::Context::default();
    let mut out = ctx.run_ui(egui::RawInput { screen_rect: Some(view), ..Default::default() }, |ui| e.canvas(ui));
    out.textures_delta.clear();
    let cache = e.zone_cache.borrow();
    let (_, fills) = cache.as_ref().expect("pours made");
    println!("zoom {:.1} px/mm", e.zoom);
    for px in [0.0f64, 0.25, 0.5, 1.0, 1.5, 2.0] {
        let level = if px == 0.0 { 0 } else { ribbon::lod_level_px(e.zoom, px) };
        let tol = ribbon::lod_tolerance(level);
        let thin = |c: &Vec<Point>| if tol > 0.0 { ribbon::simplify_closed(c, tol) } else { c.clone() };
        let (mut pieces, mut tris, mut corners_in, mut t0) = (0usize, 0usize, 0usize, std::time::Duration::ZERO);
        for (_, _, shs, _) in fills.iter() {
            for sh in shs {
                let thinned = pcb_core::zonefill::FillShape { outer: thin(&sh.outer), holes: sh.holes.iter().map(&thin).collect() };
                pieces += thinned.outer.len() + thinned.holes.iter().map(|h| h.len()).sum::<usize>();
                corners_in += sh.outer.len() + sh.holes.iter().map(|h| h.len()).sum::<usize>();
                let t = std::time::Instant::now();
                tris += thinned.triangles().len();
                t0 += t.elapsed();
            }
        }
        println!("thinned at {px:>4} px (level {level}, {:.3} mm = {:.2} px): corners {corners_in} -> {pieces}; fill triangles {tris} (made in {:.1} ms); outline triangles {}", tol, tol * e.zoom as f64, t0.as_secs_f64() * 1000.0, pieces * 2);
    }
}

/// What thinning the points of the silk (text strokes and lines) would save (set CCAD_BOARD): `cargo test --release -p app silk_thinning -- --ignored --nocapture`
#[test]
#[ignore]
fn silk_thinning() {
    let path = std::env::var("CCAD_BOARD").unwrap_or_else(|_| "../../microohm-meter/mmUser_sync.pcbjson".into());
    let board: pcb_core::Board = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    let mut e = BoardEditor::default();
    e.board = board;
    let view = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 900.0));
    e.fit_view(view);
    set_multisampled(true);
    let cache = ribbon::SilkCache::new(&e.board);
    let text_h: Vec<f64> = e.board.texts.iter().map(|t| t.height).collect();
    println!("zoom {:.1} px/mm; texts {} (height {:.2} to {:.2} mm = {:.1} to {:.1} px)", e.zoom, text_h.len(), text_h.iter().cloned().fold(f64::MAX, f64::min), text_h.iter().cloned().fold(0.0, f64::max), text_h.iter().cloned().fold(f64::MAX, f64::min) * e.zoom as f64, text_h.iter().cloned().fold(0.0, f64::max) * e.zoom as f64);
    for (name, chains) in [("plain (board silk and texts)", cache.plain.iter().collect::<Vec<_>>()), ("of parts (outlines, designators)", cache.of_parts().collect())] {
        for px in [0.0f64, 0.25, 0.5, 1.0, 1.5, 2.0] {
            let tol = if px == 0.0 { 0.0 } else { ribbon::lod_tolerance(ribbon::lod_level_px(e.zoom, px)) };
            let (mut tris, mut pts_n, mut chains_n) = (0usize, 0usize, 0usize);
            for ch in chains.iter() {
                let (lo, hi) = (e.to_screen(view, ch.lo), e.to_screen(view, ch.hi));
                if !ribbon::on_screen(view, lo, hi, ch.width as f32 * e.zoom / 2.0 + 4.0) {
                    continue;
                }
                let pts = if tol > 0.0 { ribbon::simplify_open(&ch.pts, tol) } else { ch.pts.clone() };
                let p: Vec<egui::Pos2> = pts.iter().map(|q| e.to_screen(view, *q)).collect();
                let mut mesh = egui::Mesh::default();
                ribbon::add_capped_chain(&mut mesh, &p, ch.width as f32 * e.zoom, egui::Color32::WHITE, (ch.cap_start, ch.cap_end));
                tris += mesh.indices.len() / 3;
                pts_n += p.len();
                chains_n += 1;
            }
            println!("{name:34} thinned at {px:>4} px ({:.3} mm): {chains_n} chains, {pts_n} points, {tris} triangles", tol);
        }
    }
    println!("silk line widths (micrometres) {:?}", cache.plain.iter().chain(cache.of_parts()).map(|c| (c.width * 1000.0).round() as i64).collect::<std::collections::BTreeSet<_>>().into_iter().take(6).collect::<Vec<_>>());
    set_multisampled(false);
}

/// How many triangles egui makes for a filled circle of a given radius, against the fan of `ribbon::add_disc` (`cargo test --release -p app disc_cost -- --ignored --nocapture`)
#[test]
#[ignore]
fn disc_cost() {
    let ctx = egui::Context::default();
    for r in [5.0f32, 5.5, 6.0, 6.5, 7.0, 7.5, 8.0, 9.0] {
        let mut out = ctx.run_ui(egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(400.0, 400.0))), ..Default::default() }, |ui| {
            ui.painter().circle_filled(egui::pos2(100.0, 100.0), r, egui::Color32::RED);
        });
        out.textures_delta.clear();
        let prims = ctx.tessellate(out.shapes, out.pixels_per_point);
        let egui_tris: usize = prims.iter().map(|p| match &p.primitive { egui::epaint::Primitive::Mesh(m) => m.indices.len() / 3, _ => 0 }).sum();
        let mut m = egui::Mesh::default();
        ribbon::add_disc(&mut m, egui::pos2(100.0, 100.0), r, egui::Color32::RED);
        println!("radius {r:>5}: egui {egui_tris:3} triangles, fan {:3}", m.indices.len() / 3);
    }
}

/// The triangles of the frame with every display item off, by kind of shape and the biggest single ones (set CCAD_BOARD): `cargo test --release -p app fixed_part_split -- --ignored --nocapture`
#[test]
#[ignore]
fn fixed_part_split() {
    let path = std::env::var("CCAD_BOARD").unwrap_or_else(|_| "../../microohm-meter/mmUser_sync.pcbjson".into());
    let board: pcb_core::Board = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    let mut e = BoardEditor::default();
    e.board = board;
    set_multisampled(true);
    let view = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 900.0));
    e.fit_view(view);
    e.vis = Visible { top: false, bottom: false, silk: false, parts: false, airwires: false, nets: false, zones: false, ruler: false, tracks: false, vias: false, keepouts: false, dimensions: false, drc_marks: false, inner_hidden: u32::MAX };
    let ctx = egui::Context::default();
    let mut shapes = vec![];
    for _ in 0..3 {
        let out = ctx.run_ui(egui::RawInput { screen_rect: Some(view), ..Default::default() }, |ui| e.canvas(ui));
        shapes = out.shapes;
        std::thread::sleep(std::time::Duration::from_millis(300));
    }
    let ppp = 1.0;
    let mut by_kind: std::collections::BTreeMap<String, (usize, usize)> = Default::default();
    let mut big: Vec<(usize, String)> = vec![];
    fn kind(s: &egui::Shape) -> String {
        match s {
            egui::Shape::Noop => "noop".into(),
            egui::Shape::Vec(v) => format!("vec[{}]", v.iter().map(kind).collect::<Vec<_>>().join(",")),
            egui::Shape::Circle(_) => "circle".into(),
            egui::Shape::Ellipse(_) => "ellipse".into(),
            egui::Shape::LineSegment { .. } => "line_segment".into(),
            egui::Shape::Path(_) => "path".into(),
            egui::Shape::Rect(_) => "rect".into(),
            egui::Shape::Text(_) => "text".into(),
            egui::Shape::Mesh(_) => "mesh".into(),
            egui::Shape::QuadraticBezier(_) => "bezier".into(),
            egui::Shape::CubicBezier(_) => "bezier".into(),
            egui::Shape::Callback(_) => "callback".into(),
        }
    }
    for cs in shapes {
        let k = kind(&cs.shape);
        let desc = format!("{k} clip {:?}", cs.clip_rect);
        let prims = ctx.tessellate(vec![cs], ppp);
        let n: usize = prims.iter().map(|p| match &p.primitive { egui::epaint::Primitive::Mesh(m) => m.indices.len() / 3, _ => 0 }).sum();
        let ent = by_kind.entry(k).or_default();
        ent.0 += 1;
        ent.1 += n;
        big.push((n, desc));
    }
    println!("by kind (shapes, triangles): {by_kind:?}");
    big.sort_by_key(|b| std::cmp::Reverse(b.0));
    for (n, d) in big.iter().take(8) {
        println!("  {n:5} {d}");
    }
    set_multisampled(false);
}

/// What the per-frame keys cost (set CCAD_BOARD): `cargo test --release -p app key_costs -- --ignored --nocapture`
#[test]
#[ignore]
fn key_costs() {
    let path = std::env::var("CCAD_BOARD").unwrap_or_else(|_| "../../microohm-meter/mmUser_sync.pcbjson".into());
    let board: pcb_core::Board = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    let time = |name: &str, f: &dyn Fn() -> u64| {
        let t = std::time::Instant::now();
        let mut x = 0u64;
        for _ in 0..200 {
            x ^= f();
        }
        println!("{name:28} {:7.1} us  ({x})", t.elapsed().as_secs_f64() * 1e6 / 200.0);
    };
    time("geometry_key", &|| pcb_core::zonefill::geometry_key(&board));
    time("requirements_hash", &|| pcb_core::requirements::requirements_hash(&board));
    let t = std::time::Instant::now();
    for _ in 0..200 {
        let _ = pcb_core::requirements::marks(&board);
    }
    println!("{:28} {:7.1} us", "requirements::marks", t.elapsed().as_secs_f64() * 1e6 / 200.0);
    let mut e = BoardEditor::default();
    e.board = board.clone();
    let t = std::time::Instant::now();
    for _ in 0..200 {
        let _ = e.part_boxes();
    }
    println!("{:28} {:7.1} us", "part_boxes (kept, the key)", t.elapsed().as_secs_f64() * 1e6 / 200.0);
}

#[test]
fn the_part_boxes_are_kept_until_a_pad_or_an_outline_moves() {
    let mut e = BoardEditor::default();
    e.board = Board::new("t", 40.0, 30.0);
    e.board.pads.push(pcb_core::Pad { refdes: "R1".into(), ..pcb_core::Pad::new(Point::new(10.0, 10.0), pcb_core::PadShape::Rect { w: 1.0, h: 1.0 }, None, pcb_core::Side::Top) });
    e.board.pads.push(pcb_core::Pad { refdes: "R1".into(), ..pcb_core::Pad::new(Point::new(12.0, 10.0), pcb_core::PadShape::Rect { w: 1.0, h: 1.0 }, None, pcb_core::Side::Top) });
    e.board.pads.push(pcb_core::Pad { refdes: "C1".into(), ..pcb_core::Pad::new(Point::new(20.0, 20.0), pcb_core::PadShape::Rect { w: 2.0, h: 1.0 }, None, pcb_core::Side::Top) });
    let boxes = e.part_boxes();
    assert_eq!(boxes.len(), 2);
    assert_eq!(boxes["R1"], (Point::new(9.5, 9.5), Point::new(12.5, 10.5)));
    assert!(std::rc::Rc::ptr_eq(&boxes, &e.part_boxes()), "the same state: the same boxes, not worked out again");
    // a pad moves: new boxes
    e.board.pads[1].pos.x = 15.0;
    assert_eq!(e.part_boxes()["R1"], (Point::new(9.5, 9.5), Point::new(15.5, 10.5)));
    // a line of the outline of a part grows the box
    e.board.silk.push(pcb_core::SilkLine { a: Point::new(8.0, 9.0), b: Point::new(8.0, 11.0), width: 0.15, side: pcb_core::Side::Top, refdes: "R1".into() });
    assert_eq!(e.part_boxes()["R1"].0, Point::new(8.0, 9.0));
    assert!(!e.part_boxes().contains_key("U9"));
}

#[test]
fn the_pairs_lesson_goes_from_unequal_pairs_to_equal_ones_and_ends_with_a_clean_drc() {
    use pcb_core::diffpair::{match_pairs, pair_report};
    let mut sch = crate::schematic::SchEditor::default();
    assert!(sch.load_sample(BoardEditor::pairs_lesson_circuit()));
    let mut e = BoardEditor::default();
    e.adopt(serde_json::from_str(BoardEditor::pairs_lesson_board()).unwrap(), None);
    e.start_pairs_lesson();
    assert_eq!(e.lesson_progress(), 0);
    assert_eq!(e.board.diff_pairs.len(), 2);
    // the board as given is clean, though the two pairs differ by more than 10 mm
    e.run_drc();
    assert!(e.violations.is_empty(), "{:?}", e.violations);
    assert_eq!(e.lesson_progress(), 1);
    let means = |e: &BoardEditor| -> Vec<f64> { e.board.diff_pairs.iter().map(|d| { let r = pair_report(&e.board, d); (r.len_p + r.len_n) / 2.0 }).collect() };
    let m = means(&e);
    assert!((m[0] - m[1]).abs() > 10.0, "{m:?}");
    // the pairs are brought to one length ("ペアどうしの長さを合わせる")
    e.checkpoint();
    let pairs = e.board.diff_pairs.clone();
    let r = match_pairs(&mut e.board, &pairs, None, &e.meander);
    assert!(r.pairs.iter().all(|(_, _, res)| res.is_ok()), "{r:?}");
    let m = means(&e);
    assert!((m[0] - m[1]).abs() < 0.3, "{m:?}");
    assert_eq!(e.lesson_progress(), 2);
    // the last step is a new DRC run (an edit put the old one back), and it names nothing: the gap was kept
    e.run_drc();
    assert!(e.violations.is_empty(), "{:?}", e.violations);
    assert_eq!(e.lesson_progress(), 3);
    assert_eq!(e.finished_board_lesson(), Some("board_pairs"));
}

#[test]
fn the_repair_lesson_breaks_a_good_board_and_ends_when_the_checks_agree_again() {
    let mut sch = crate::schematic::SchEditor::default();
    assert!(sch.load_sample(BoardEditor::repair_lesson_circuit()));
    let mut e = BoardEditor::default();
    e.adopt(serde_json::from_str(BoardEditor::repair_lesson_board()).unwrap(), None);
    e.start_repair_lesson();
    assert_eq!(e.lesson_progress(), 0);
    assert_eq!(e.repair_faults().len(), 5, "this board can have every kind of fault");
    let good = e.board.clone();
    // a fault goes in: one undo step, the symptom on the status line, the checks find something
    let undo = e.undo.len();
    e.repair_inject(3);
    assert!(e.repair.is_some());
    assert_eq!(e.undo.len(), undo + 1);
    assert!(e.status.contains("症状"), "{}", e.status);
    assert_eq!(e.lesson_progress(), 1);
    // the learner looks with a check
    e.run_drc();
    assert_eq!(e.lesson_progress(), 2);
    // asked too early: not mended yet
    e.repair_check();
    assert!(!e.repair.as_ref().unwrap().fixed);
    assert_eq!(e.lesson_progress(), 2);
    // the answer names the cause and puts a mark on the board
    e.repair_reveal();
    assert_eq!(e.violations.len(), 1);
    // mended (the board as it was stands in for the hand work)
    e.checkpoint();
    e.board = good.clone();
    e.repair_check();
    assert!(e.repair.as_ref().unwrap().fixed, "{}", e.status);
    assert_eq!(e.lesson_progress(), 3);
    assert_eq!(e.finished_board_lesson(), Some("board_repair"));
    // another fault: the board goes back to the good one first, and the fault is a different one for the next seed
    e.repair_again();
    assert!(!e.repair.as_ref().unwrap().fixed);
    assert!(pcb_core::breakage::health(&e.board).total() > 0);
}

#[test]
fn the_text_tool_puts_a_free_text_that_is_picked_moved_turned_and_deleted() {
    let mut e = BoardEditor::default();
    e.tool = Tool::Text;
    e.click(p(10.0, 10.0));
    let i = e.board.texts.len() - 1;
    assert_eq!(e.selected, Some(Item::Text(i)));
    assert_eq!((e.board.texts[i].text.as_str(), e.board.texts[i].refdes.as_str()), ("TEXT", ""));
    assert!(e.board.texts[i].height >= e.board.rules.min_silk_text);
    // picked by a click on it, and not as a designator
    e.tool = Tool::Select;
    e.selected = None;
    assert_eq!(e.hit_test(p(10.0, 10.0)), Some(Item::Text(i)));
    // a box round it takes it too; a group move moves it
    e.multi = vec![Item::Text(i)];
    assert_eq!(e.rotate_group(&[Item::Text(i)]), 1);
    assert_eq!(e.board.texts[i].rot, 1);
    // Delete takes it away, and undo brings it back
    e.delete(Item::Text(i));
    assert!(e.board.texts.is_empty());
    e.undo();
    assert_eq!(e.board.texts.len(), 1);
}

#[test]
fn a_code_is_put_like_a_text_and_letters_in_copper_are_picked_as_one_text() {
    use pcb_core::model::Art;
    let mut e = BoardEditor::default();
    e.tool = Tool::Text;
    e.text_kind = 1;
    e.click(p(20.0, 20.0));
    assert_eq!((e.selected, e.board.texts[0].art.clone()), (Some(Item::Text(0)), Some(Art::Qr)));
    e.tool = Tool::Select;
    e.selected = None;
    // anywhere on it, not only at its middle
    assert_eq!(e.hit_test(p(25.0, 15.0)), Some(Item::Text(0)));
    let mut cache = ribbon::SilkCache::new(&e.board);
    let (n, strokes) = (cache.ink.len(), cache.plain.len());
    assert!(n > 100);
    e.board.texts[0].invert = true;
    cache.update(&e.board);
    assert_ne!(cache.ink.len(), n);
    // the letters turn into pads that nobody picks one by one
    e.tool = Tool::Text;
    e.text_kind = 0;
    e.click(p(40.0, 5.0));
    pcb_core::silkedit::set_text(&mut e.board, 1, &pcb_core::silkedit::TextChange { copper: Some(true), ..Default::default() }).unwrap();
    assert!(!e.board.pads.is_empty());
    e.tool = Tool::Select;
    let on = e.board.pads[0].pos;
    assert_eq!(e.hit_test(on), Some(Item::Text(1)));
    cache.update(&e.board);
    assert_eq!(cache.plain.len(), strokes, "letters in copper are not silk");
    e.delete(Item::Text(1));
    pcb_core::silkart::sync_copper_texts(&mut e.board);
    assert!(e.board.pads.is_empty());
}

#[test]
fn a_silk_line_is_drawn_with_the_width_last_set_and_never_thinner_than_the_fab_prints() {
    let mut e = BoardEditor::default();
    e.silk_width = 0.05;
    e.tool = Tool::Silk;
    e.click(p(1.0, 1.0));
    e.click(p(9.0, 1.0));
    assert_eq!(e.board.silk.last().unwrap().width, e.board.rules.min_silk_width);
}

#[test]
fn smd_pad_tool_uses_its_own_size_and_shape() {
    let mut e = BoardEditor::default();
    e.tool = Tool::PadSmd;
    e.smd_w = 0.6;
    e.smd_h = 1.5;
    e.pad_drill = 2.0; // the through-hole tool's setting: no business of a surface pad
    e.click(p(5.0, 5.0));
    let pad = e.board.pads.last().unwrap();
    assert_eq!(pad.shape, PadShape::Rect { w: 0.6, h: 1.5 });
    assert!(pad.drill.is_none(), "a surface pad has no hole");
    e.smd_oval = true;
    e.click(p(8.0, 5.0));
    assert_eq!(e.board.pads.last().unwrap().shape, PadShape::Oval { w: 0.6, h: 1.5 });
}

/// The net under the pointer glows in the Select tool and in the Track tool before a track is started (not while one is drawn).
#[test]
fn hover_glow_in_select_and_track_tools() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
    let mut sch = crate::schematic::SchEditor::default();
    sch.load_path(root.join("mixed_signal.schjson"));
    let mut e = BoardEditor::default();
    e.import_from_schematic(&sch);
    e.board.set_rect_outline(0.0, 0.0, 80.0, 60.0);
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 900.0));
    e.fit_view(screen);
    let ctx = egui::Context::default();
    let pad = e.board.pads.iter().find(|p| !p.net.is_empty()).unwrap().clone();
    let p = e.to_screen(screen, pad.pos);
    let hover = |e: &mut BoardEditor| {
        for _ in 0..2 {
            let mut out = ctx.run_ui(egui::RawInput { screen_rect: Some(screen), events: vec![egui::Event::PointerMoved(p)], ..Default::default() }, |ui| e.canvas(ui));
            out.textures_delta.clear();
        }
        e.hover_net.as_ref().map(|(n, _)| n.clone())
    };
    assert_eq!(hover(&mut e), Some(pad.net.clone()), "select tool");
    e.tool = Tool::Track;
    assert_eq!(hover(&mut e), Some(pad.net.clone()), "track tool, nothing started");
    e.pending = Some(pad.pos);
    assert_eq!(hover(&mut e), None, "track tool, a track being drawn");
}

/// The pad under the pointer gets its dimensions drawn on it in the Track tool (also while a track is drawn), not in the Select tool.
#[test]
fn the_pad_under_the_pointer_shows_its_size() {
    let mut e = BoardEditor::default();
    e.board.set_rect_outline(0.0, 0.0, 40.0, 30.0);
    let mut chip = Pad::new(Point::new(10.0, 10.0), PadShape::Rect { w: 1.025, h: 1.4 }, None, Side::Top);
    chip.refdes = "R1".into();
    chip.pin = "2".into();
    chip.net = "VCC".into();
    e.board.pads.push(chip);
    let mut tht = Pad::new(Point::new(20.0, 10.0), PadShape::Circle { d: 1.85 }, Some(1.0), Side::Top);
    tht.refdes = "J1".into();
    tht.pin = "1".into();
    e.board.pads.push(tht);
    // the lengths of the dimensions: as many decimals as they have
    assert_eq!([super::pad_dims::mm(1.025), super::pad_dims::mm(1.4), super::pad_dims::mm(1.0)], ["1.025", "1.4", "1"]);
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 900.0));
    e.fit_view(screen);
    let ctx = egui::Context::default();
    let p = e.to_screen(screen, Point::new(10.0, 10.0));
    let hover = |e: &mut BoardEditor| {
        for _ in 0..2 {
            let mut out = ctx.run_ui(egui::RawInput { screen_rect: Some(screen), events: vec![egui::Event::PointerMoved(p)], ..Default::default() }, |ui| e.canvas(ui));
            out.textures_delta.clear();
        }
        e.hover_pad.map(|(j, _)| j)
    };
    assert_eq!(hover(&mut e), None, "not in the select tool");
    e.tool = Tool::Track;
    assert_eq!(hover(&mut e), Some(0), "track tool");
    e.pending = Some(Point::new(5.0, 5.0));
    assert_eq!(hover(&mut e), Some(0), "while a track is drawn");
    e.tool = Tool::Via;
    e.pending = None;
    assert_eq!(hover(&mut e), None, "not in the other tools");
}
