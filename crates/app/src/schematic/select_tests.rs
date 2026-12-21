use super::*;

/// R1 at (0,0) and R2 at (10,0), a wire between them and a label near R2.
fn editor() -> SchEditor {
    let mut e = SchEditor::default();
    e.sch = Schematic::default();
    e.sch.add(Kind::Resistor, (0, 0), 0);
    e.sch.add(Kind::Resistor, (10, 0), 0);
    e.sch.wires.push(Wire { a: (2, 0), b: (8, 0) });
    e.sch.labels.push(Label { pos: (10, -4), text: "X".into() });
    e
}

#[test]
fn undo_and_redo_step_through_committed_edits() {
    let mut e = editor();
    e.reset_history();
    e.sch.wires.push(Wire { a: (0, 5), b: (4, 5) });
    e.commit_history();
    e.sch.labels.clear();
    e.commit_history();
    assert_eq!((e.sch.wires.len(), e.sch.labels.len()), (2, 0));
    e.undo();
    assert_eq!((e.sch.wires.len(), e.sch.labels.len()), (2, 1));
    e.undo();
    assert_eq!(e.sch.wires.len(), 1);
    e.undo(); // nothing left
    assert_eq!(e.sch.wires.len(), 1);
    e.redo();
    e.redo();
    assert_eq!((e.sch.wires.len(), e.sch.labels.len()), (2, 0));
    // a new edit discards the redo history
    e.undo();
    e.sch.wires.clear();
    e.commit_history();
    e.redo();
    assert_eq!(e.sch.wires.len(), 0);
}

#[test]
fn uncommitted_edit_is_undone_in_one_step() {
    let mut e = editor();
    e.reset_history();
    e.sch.components[0].value = "47k".into();
    e.undo(); // commits the pending edit first, then reverts it
    assert_ne!(e.sch.components[0].value, "47k");
    e.redo();
    assert_eq!(e.sch.components[0].value, "47k");
}

#[test]
fn live_update_reruns_the_open_analysis_after_an_edit() {
    let mut e = editor();
    e.run_dc();
    e.live = true;
    e.live_update(); // first call syncs the snapshot
    let before = e.dc.as_ref().unwrap().signature.clone();
    e.sch.components[0].value = "2.2k".into();
    assert_ne!(e.dc.as_ref().unwrap().signature, e.signature(), "stale before the live update");
    e.live_update();
    assert_eq!(e.dc.as_ref().unwrap().signature, e.signature());
    assert_ne!(e.dc.as_ref().unwrap().signature, before);
    e.live = false;
    e.sch.components[0].value = "3.3k".into();
    e.live_update();
    assert_ne!(e.dc.as_ref().unwrap().signature, e.signature(), "off: nothing is recomputed");
}

#[test]
fn dc_result_colours_every_wire_and_reports_part_currents() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples/led.schjson");
    let mut e = editor();
    e.sch = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    e.run_dc();
    let dc = e.dc.as_ref().unwrap();
    let res = dc.outcome.as_ref().expect("the LED example converges");
    assert_eq!(dc.wire_v.len(), e.sch.wires.len());
    assert!(dc.wire_v.iter().all(|v| v.is_some()), "every wire belongs to a net with a voltage");
    assert!(dc.v_range.1 > dc.v_range.0);
    assert!(e.sch.components.iter().filter(|c| !c.kind.is_power_symbol()).all(|c| res.element(&c.refdes).is_some()));
    // 0 V is the neutral step, the top of the range the last warm step
    assert_eq!((volt_step(0.0, (0.0, 5.0), false), volt_step(5.0, (0.0, 5.0), false)), (0, 5));
    let p = crate::canvas_theme::palette();
    assert_eq!((step_colour(0), step_colour(5)), (p.zero, p.above[4]));
}

#[test]
fn parts_may_touch_but_not_overlap_and_ground_symbols_sit_on_pins() {
    let e = editor(); // R1 at (0,0), R2 at (10,0); a resistor is 4 wide and 2 tall
    let r = |pos, rot| e.would_overlap(Kind::Resistor, extents(Kind::Resistor), pos, rot, &[]);
    assert!(r((0, 0), 0), "exactly on top of R1");
    assert!(r((3, 0), 0), "half on R1");
    assert!(r((0, 1), 0), "shifted one row");
    assert!(!r((4, 0), 0), "pins meeting end to end is the normal way to join parts");
    assert!(!r((0, 2), 0), "stacked with the edges touching");
    assert!(!r((4, 0), 1) && !r((3, 0), 1), "a vertical resistor beside R1 fits");
    assert!(r((1, 0), 1), "a vertical resistor across R1 does not");
    // moving a part does not collide with itself
    assert!(!e.would_overlap(Kind::Resistor, extents(Kind::Resistor), (0, 0), 0, &[0]));
    // a ground symbol sits right on R1's pin, but not in the middle of it
    assert!(!e.would_overlap(Kind::Ground, extents(Kind::Ground), (2, 0), 0, &[]));
    assert!(e.would_overlap(Kind::Ground, extents(Kind::Ground), (0, 0), 0, &[]));
}

#[test]
fn rotating_into_a_neighbour_is_refused() {
    let mut e = editor(); // R1 at (0,0) fills x -2..2, y -1..1
    e.sch.add(Kind::Resistor, (0, 2), 0); // R3 right above it, edges touching
    e.rotate_comp(2); // upright it would span y 0..4 and cut into R1
    assert_eq!(e.sch.components[2].rot, 0);
    e.sch.components[2].pos = (0, 5); // clear of everything
    e.rotate_comp(2);
    assert_eq!(e.sch.components[2].rot, 1);
}

#[test]
fn window_box_needs_full_enclosure_and_crossing_box_accepts_a_touch() {
    let e = editor();
    // covers R1 completely and only the left part of R2 and of the wire's far end
    let (a, b) = ((-4.0, -3.0), (9.0, 3.0));
    let window = e.objects_in_box(a, b, false);
    assert!(window.contains(&Sel::Comp(0)));
    assert!(!window.contains(&Sel::Comp(1)), "R2 is only partly inside");
    assert!(window.contains(&Sel::Wire(0)), "the wire (2..8) is fully inside");
    assert!(!window.contains(&Sel::Label(0)));
    let crossing = e.objects_in_box(a, b, true);
    assert!(crossing.contains(&Sel::Comp(0)) && crossing.contains(&Sel::Comp(1)));
    // a box that only grazes the wire in the middle
    let graze = e.objects_in_box((4.0, -1.0), (5.0, 1.0), true);
    assert_eq!(graze, vec![Sel::Wire(0)]);
    assert!(e.objects_in_box((4.0, -1.0), (5.0, 1.0), false).is_empty());
}

#[test]
fn selecting_many_then_deleting_removes_exactly_those() {
    let mut e = editor();
    let items = e.objects_in_box((-4.0, -3.0), (9.0, 3.0), true);
    e.set_selection(items);
    assert!(e.selected.is_none() && e.multi.len() >= 3);
    e.delete_selected();
    assert!(e.sch.components.is_empty() && e.sch.wires.is_empty());
    assert_eq!(e.sch.labels.len(), 1, "the label was outside the box");
    // a single hit goes to the normal selection
    let mut e = editor();
    e.set_selection(vec![Sel::Label(0)]);
    assert_eq!(e.selected, Some(Sel::Label(0)));
    assert!(e.multi.is_empty());
}

#[test]
fn labels_on_a_pin_without_a_wire_belong_to_the_part() {
    let mut e = editor();
    let pins = e.sch.components[0].pins();
    let free = pins.iter().find(|p| p.1 != (2, 0)).unwrap().1;
    e.sch.labels.push(Label { pos: free, text: "A".into() }); // on a free pin
    e.sch.labels.push(Label { pos: (2, 0), text: "B".into() }); // on the pin the wire ends on
    assert_eq!(e.attached_labels(0), vec![1]);
    assert!(e.attached_labels(1).is_empty());
}

#[test]
fn labels_on_pins_turn_with_the_part() {
    let mut e = SchEditor::default();
    e.sch = Schematic::default();
    e.sch.add(Kind::Resistor, (20, 20), 0);
    let pin1 = e.sch.components[0].pins()[0].1;
    e.sch.labels.push(Label { pos: pin1, text: "A".into() });
    e.rotate_comp(0);
    assert_eq!(e.sch.components[0].rot, 1);
    assert_eq!(e.sch.labels[0].pos, e.sch.components[0].pins()[0].1);
    assert_ne!(e.sch.labels[0].pos, pin1);
}

/// A resistor with a label on each pin (R1 at (0,0) of `editor()` has the wire on pin 2, so use a fresh sheet).
fn sheet_with_labelled_resistor() -> SchEditor {
    let mut e = SchEditor::default();
    e.sch = Schematic::default();
    e.sch.add(Kind::Resistor, (20, 20), 0);
    let pins = e.sch.components[0].pins();
    e.sch.labels.push(Label { pos: pins[0].1, text: "A".into() });
    e.sch.labels.push(Label { pos: pins[1].1, text: "B".into() });
    e
}

#[test]
fn copy_and_paste_bring_the_part_with_the_labels_on_its_pins() {
    let mut e = sheet_with_labelled_resistor();
    e.selected = Some(Sel::Comp(0));
    assert!(e.copy_selection());
    e.paste_clipboard();
    assert_eq!(e.sch.components.len(), 2);
    assert_eq!(e.sch.labels.len(), 4, "the copy has its own two labels");
    let (a, b) = (&e.sch.components[0], &e.sch.components[1]);
    assert_eq!(b.refdes, "R2");
    let moved = (b.pos.0 - a.pos.0, b.pos.1 - a.pos.1);
    assert_ne!(moved, (0, 0));
    // each pasted label sits on a pin of the pasted part, with the same text
    let pins: Vec<Pt> = b.pins().into_iter().map(|p| p.1).collect();
    for text in ["A", "B"] {
        assert!(e.sch.labels.iter().any(|l| l.text == text && pins.contains(&l.pos)), "{text}");
    }
    // the pasted part and its two labels are selected together (so one drag moves all of them), and it does not lie on the first one
    assert_eq!(e.selected, None);
    assert_eq!(e.multi.len(), 3);
    assert!(e.multi.contains(&Sel::Comp(1)));
    assert!(!e.would_overlap(b.kind, comp_extents(b), b.pos, b.rot, &[1]));
}

#[test]
fn paste_never_joins_the_copy_to_something_on_the_sheet() {
    let mut e = editor(); // R1 and R2 with a wire between them
    e.multi = vec![Sel::Comp(0), Sel::Comp(1), Sel::Wire(0)];
    assert!(e.copy_selection());
    e.paste_clipboard();
    assert_eq!(e.sch.components.len(), 4);
    assert_eq!(e.sch.wires.len(), 2);
    assert_eq!(e.multi.len(), 3, "the three pasted things are selected");
    // no pin, wire end or label of the copy is on one of the original
    let old: Vec<Pt> = e.sch.components[..2].iter().flat_map(|c| c.pins().into_iter().map(|p| p.1)).chain([(2, 0), (8, 0), (10, -4)]).collect();
    let new: Vec<Pt> = e.sch.components[2..].iter().flat_map(|c| c.pins().into_iter().map(|p| p.1)).chain([e.sch.wires[1].a, e.sch.wires[1].b]).collect();
    assert!(new.iter().all(|p| !old.contains(p)));
}

#[test]
fn cut_removes_the_selection_and_paste_brings_it_back_and_undo_takes_the_paste_back() {
    let mut e = sheet_with_labelled_resistor();
    e.reset_history();
    e.selected = Some(Sel::Comp(0));
    e.cut_selection();
    assert!(e.sch.components.is_empty());
    e.commit_history();
    e.paste_clipboard();
    e.commit_history();
    assert_eq!(e.sch.components.len(), 1);
    assert_eq!(e.sch.components[0].refdes, "R1", "nothing is left on the sheet, so the first free number is R1");
    e.undo();
    assert!(e.sch.components.is_empty(), "undo takes the paste back");
}

#[test]
fn paste_with_nothing_copied_says_so_and_changes_nothing() {
    let mut e = editor();
    let before = (e.sch.components.len(), e.sch.wires.len(), e.sch.labels.len());
    e.paste_clipboard();
    assert_eq!(before, (e.sch.components.len(), e.sch.wires.len(), e.sch.labels.len()));
    assert!(e.status.contains("Ctrl+C"));
    e.selected = None;
    e.multi.clear();
    assert!(!e.copy_selection());
}

#[test]
fn pasting_one_thing_selects_it_as_the_single_selection() {
    let mut e = SchEditor::default();
    e.sch = Schematic::default();
    e.sch.add(Kind::Resistor, (20, 20), 0);
    e.selected = Some(Sel::Comp(0));
    e.duplicate_selection(); // a part with no label on its pins: one thing is pasted
    assert_eq!(e.sch.components.len(), 2);
    assert_eq!(e.selected, Some(Sel::Comp(1)));
    assert!(e.multi.is_empty());
}

#[test]
fn a_bus_label_numbers_the_pins_one_after_another_and_names_the_bus_on_the_line() {
    let mut e = SchEditor::default();
    e.add_bus((0, 0), (10, 0));
    assert_eq!(e.sch.buses.len(), 1);
    e.add_bus((10, 0), (14, 6));
    assert_eq!(e.sch.buses.len(), 3, "a slanted run bends like a wire");
    e.label_text = "D[0..2]".into();
    // off the line: the members in turn, then nothing more
    assert_eq!(e.next_label((20, 20)).as_deref(), Some("D0"));
    assert_eq!(e.next_label((20, 22)).as_deref(), Some("D1"));
    assert_eq!(e.next_label((20, 24)).as_deref(), Some("D2"));
    assert_eq!(e.next_label((20, 26)), None);
    assert!(e.status.contains("全部付けました"));
    // on the line: the bus name itself
    assert_eq!(e.next_label((4, 0)).as_deref(), Some("D[0..2]"));
    // a new text starts again from the first member
    e.label_text = "A[1..2]".into();
    assert_eq!(e.next_label((20, 20)).as_deref(), Some("A1"));
    // an ordinary name counts up only when asked to
    e.label_text = "SIG3".into();
    assert_eq!(e.next_label((0, 20)).as_deref(), Some("SIG3"));
    assert_eq!(e.label_text, "SIG3");
    e.label_step = true;
    assert_eq!(e.next_label((0, 20)).as_deref(), Some("SIG3"));
    assert_eq!(e.label_text, "SIG4");
}

#[test]
fn bus_lines_can_be_picked_moved_and_deleted_with_undo() {
    let mut e = editor();
    e.reset_history();
    e.add_bus((0, 8), (12, 8));
    e.commit_history();
    assert_eq!(e.pick((5.0, 8.1)), Some(Sel::Bus(0)));
    e.selected = Some(Sel::Bus(0));
    e.delete_selected();
    assert!(e.sch.buses.is_empty());
    e.commit_history();
    e.undo();
    assert_eq!(e.sch.buses.len(), 1);
    // a box selects it, and a group drag takes it along
    let hits = e.objects_in_box((-1.0, 7.0), (13.0, 9.0), false);
    assert!(hits.contains(&Sel::Bus(0)));
    e.multi = hits;
    e.start_group_drag((0, 8));
    assert_eq!(e.gdrag.as_ref().unwrap().buses.len(), 1);
}

/// After the circuit changes, the DC result stays (faint, with the band) and each wire keeps its voltage by its ends,
/// so an added wire gets none and the old wires do not swap colours.
#[test]
fn an_old_dc_result_stays_faint_and_wires_keep_their_own_voltage() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples/led.schjson");
    let mut e = editor();
    e.sch = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    e.run_dc();
    e.sig_cache = e.signature();
    assert!(!e.dc_stale());
    let before: Vec<Option<f64>> = (0..e.sch.wires.len()).map(|i| e.wire_voltage(e.dc.as_ref().unwrap(), i)).collect();
    // a new wire at the front shifts every index
    e.sch.wires.insert(0, sch_core::Wire { a: (90, 90), b: (95, 90) });
    e.sig_cache = e.signature();
    assert!(e.dc_stale(), "the circuit changed");
    let d = e.dc.as_ref().unwrap();
    assert_eq!(e.wire_voltage(d, 0), None, "the new wire has no voltage yet");
    let after: Vec<Option<f64>> = (1..e.sch.wires.len()).map(|i| e.wire_voltage(d, i)).collect();
    assert_eq!(after, before, "the old wires keep their own voltages");
}

/// A dragged part follows the pointer even over another part (no snagging): there it is marked (`drag_blocked`, drawn red), and
/// letting go there puts it back where the drag began; let go in a free place, it stays. The same for a group.
#[test]
fn a_drag_over_another_part_follows_and_goes_back_when_let_go_there() {
    let mut e = editor();
    let (a, b) = (e.sch.components[0].pos, e.sch.components[1].pos);
    // one part, over the other and let go there: back
    e.drag_from = Some(e.sch.clone());
    e.begin_stretch(&[0]);
    e.drag_part_to(0, b);
    assert_eq!(e.sch.components[0].pos, b, "it follows the pointer onto the other part");
    assert_eq!(e.drag_blocked, vec![0]);
    e.end_part_drag();
    assert_eq!(e.sch.components[0].pos, a, "let go on another part: back where it began");
    assert!(e.drag_blocked.is_empty() && e.drag_from.is_none());
    // over the other part and on to a free place: it stays there
    e.drag_from = Some(e.sch.clone());
    e.begin_stretch(&[0]);
    e.drag_part_to(0, b);
    e.drag_part_to(0, (0, 20));
    assert!(e.drag_blocked.is_empty());
    e.end_part_drag();
    assert_eq!(e.sch.components[0].pos, (0, 20));
    // a group (both parts) moved onto nothing else: never blocked
    e.multi = vec![Sel::Comp(0), Sel::Comp(1)];
    e.start_group_drag((0, 0));
    e.drag_group_to((5, 5));
    assert!(e.drag_blocked.is_empty());
    e.end_part_drag();
    // one part of a group onto a part left out of it: marked, and let go there the whole group goes back
    e.sch.add(Kind::Resistor, (30, 0), 0);
    let before: Vec<Pt> = e.sch.components.iter().map(|c| c.pos).collect();
    e.multi = vec![Sel::Comp(0), Sel::Comp(1)];
    e.start_group_drag(before[1]);
    e.drag_group_to((30, 0));
    assert!(e.drag_blocked.contains(&1), "{:?}", e.drag_blocked);
    e.end_part_drag();
    assert_eq!(e.sch.components.iter().map(|c| c.pos).collect::<Vec<_>>(), before);
}

/// Ground and power symbols: two may not lie on each other, one may not sit inside a part, but one on a part's pin end is fine (as
/// the samples put them). The same the other way round, a part dragged onto a ground.
#[test]
fn ground_symbols_do_not_overlap_each_other_or_sit_inside_a_part() {
    let mut e = SchEditor::default();
    e.sch = Schematic::default();
    let r = e.sch.add(Kind::Resistor, (0, 0), 0);
    let g = e.sch.add(Kind::Ground, (20, 0), 0);
    let ext = extents(Kind::Ground);
    // on the other ground, and a little off it (still overlapping): no
    assert!(e.would_overlap(Kind::Ground, ext, (20, 0), 0, &[]));
    assert!(e.would_overlap(Kind::Ground, ext, (21, 0), 0, &[]));
    // next to it: fine
    assert!(!e.would_overlap(Kind::Ground, ext, (24, 0), 0, &[]));
    // on the resistor's pin end: fine; in the middle of the resistor: no
    let tip = e.sch.components[r].pins()[0].1;
    assert!(!e.would_overlap(Kind::Ground, ext, tip, 0, &[]));
    assert!(e.would_overlap(Kind::Ground, ext, (0, 0), 0, &[]));
    // the resistor dragged so the ground's point is inside it: no
    let c = &e.sch.components[r];
    assert!(e.would_overlap(c.kind, comp_extents(c), (20, 0), c.rot, &[r]));
    // a ground dragged onto the other: it follows, is marked, and goes back when let go there
    let g2 = e.sch.add(Kind::Ground, (30, 0), 0);
    e.drag_from = Some(e.sch.clone());
    e.begin_stretch(&[g2]);
    e.drag_part_to(g2, (20, 0));
    assert_eq!(e.drag_blocked, vec![g2]);
    e.end_part_drag();
    assert_eq!(e.sch.components[g2].pos, (30, 0));
    assert_eq!(e.sch.components[g].pos, (20, 0));
}

/// "選んだ部分を子シートにする": the chosen part goes to a new sheet and its box is left chosen; with nothing chosen it says why.
#[test]
fn the_chosen_parts_become_a_child_sheet() {
    let mut e = editor();
    assert!(e.why_not(crate::actions::Act::ToSheet).is_some());
    e.multi = vec![Sel::Comp(1)];
    e.run_act(crate::actions::Act::ToSheet);
    assert_eq!(e.sch.sheet_count(), 2, "{}", e.status);
    let Some(Sel::Comp(i)) = e.selected else { panic!("the box is chosen: {}", e.status) };
    assert!(e.sch.components[i].sub.is_some());
    assert!(e.sch.components.iter().all(|c| c.refdes != "R2"));
}

/// Drawing a wire that ends partway along another cuts that one in two, so each half can be picked and deleted alone; drawing
/// over a wire leaves no hidden second wire under it.
#[test]
fn drawing_a_wire_cuts_the_one_it_joins_and_drops_overlaps() {
    let mut e = editor();
    e.sch.wires.clear();
    e.add_wire((0, 20), (10, 20));
    e.add_wire((4, 20), (4, 26));
    assert_eq!(e.sch.wires.len(), 3, "{:?}", e.sch.wires);
    let half = e.pick((2.0, 20.0));
    assert!(matches!(half, Some(Sel::Wire(_))));
    e.selected = half;
    e.delete_selected();
    assert_eq!(e.sch.wires.len(), 2, "only the left half is gone");
    assert!(e.pick((7.0, 20.0)).is_some());
    e.add_wire((5, 20), (9, 20));
    assert_eq!(e.sch.wires.len(), 2, "drawn over the right half: still one wire there");
}
