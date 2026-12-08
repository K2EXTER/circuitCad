//! Mouse interaction on the board: rubber-band selection and what the pointer does for the active tool.

use super::*;

impl BoardEditor {
    pub(super) fn box_selection(&mut self, ui: &egui::Ui, resp: &egui::Response, rect: Rect, painter: &egui::Painter) {
        // rubber-band selection: left drag = fully enclosed, right drag = anything touched
        if self.tool == Tool::Select {
            let origin = ui.input(|i| i.pointer.press_origin());
            for (btn, crossing) in [(egui::PointerButton::Primary, false), (egui::PointerButton::Secondary, true)] {
                if resp.drag_started_by(btn) && self.drag_part.is_none() && self.gdrag.is_none()
                    && let Some(o) = origin {
                        let w0 = self.to_world(rect, o);
                        // a left drag that starts on a part or wire moves it instead (below); the inside
                        // of a copper pour does not count, or a box could not be drawn over one
                        if self.zone_handle_at(w0).is_some() {
                            // a corner of the pour is grabbed instead (pointer())
                        } else if crossing || ui.input(|i| i.modifiers.command) || self.hit_test(w0).is_none_or(|h| matches!(h, Item::Zone(_)) || self.is_locked_item(&h)) {
                            self.boxsel = Some(BoxSel { start: w0, crossing });
                        }
                    }
            }
            if let Some(b) = &self.boxsel {
                let cur = ui.input(|i| i.pointer.latest_pos()).map(|p| self.to_world(rect, p)).unwrap_or(b.start);
                let r = Rect::from_two_pos(self.to_screen(rect, b.start), self.to_screen(rect, cur));
                let (fill, line) = if b.crossing {
                    (Color32::from_rgba_unmultiplied(60, 200, 90, 40), Color32::from_rgb(80, 220, 110))
                } else {
                    (Color32::from_rgba_unmultiplied(80, 140, 255, 40), Color32::from_rgb(110, 160, 255))
                };
                painter.rect_filled(r, 0.0, fill);
                painter.rect_stroke(r, 0.0, Stroke::new(1.2, line), egui::StrokeKind::Inside);
                if resp.drag_stopped() {
                    let (start, crossing) = (b.start, b.crossing);
                    let mut items = self.items_in_box(start, cur, crossing);
                    if ui.input(|i| i.modifiers.command) {
                        // Ctrl: what the box holds is toggled (added if not selected, taken out if selected)
                        self.toggle_in_selection(&items);
                        self.boxsel = None;
                        return;
                    }
                    if ui.input(|i| i.modifiers.shift) {
                        let mut all = self.multi.clone();
                        all.extend(self.selected);
                        for it in items {
                            if !all.contains(&it) {
                                all.push(it);
                            }
                        }
                        items = all;
                    }
                    self.status = format!("{} 個を選択 ({}範囲)", items.len(), if crossing { "接触した物を含む" } else { "完全に囲んだ" });
                    self.set_selection(items);
                    self.boxsel = None;
                }
            }
        } else {
            self.boxsel = None;
        }
    }

    /// The pad centre (or end of a long pad), via centre or track end close to `w` (within 10 px), for routing and vias to meet what is
    /// already there, whatever the grid: off-grid footprints, and the tracks the auto-router laid.
    pub(super) fn snap_object(&self, w: Point) -> Option<Point> {
        let tol = 10.0 / self.zoom as f64;
        let pads = self.board.pads.iter().filter(|p| p.drill.is_some() || p.side == self.side).map(|p| p.pos);
        let vias = self.board.vias.iter().map(|v| v.pos);
        let ends = self.board.tracks.iter().filter(|t| t.side == self.side).flat_map(|t| [t.a, t.b]);
        // routing also snaps to the two ends of a long pad, so two tracks can leave it side by side
        let pad_ends = if self.tool == Tool::Track { self.pad_end_points() } else { vec![] };
        pads.chain(vias).chain(ends).chain(pad_ends).filter(|c| c.dist(w) <= tol).min_by(|a, b| a.dist(w).total_cmp(&b.dist(w)))
    }

    pub(super) fn pointer(&mut self, resp: &egui::Response, rect: Rect, painter: &egui::Painter) -> Option<Point> {
        let mut sp = None;
        if let Some(pos) = resp.hover_pos() {
            let w = self.to_world(rect, pos);
            let mut p = Point::new(snap(w.x, self.grid), snap(w.y, self.grid));
            if self.tool == Tool::Track {
                // the ends of the pads near the cursor, where the route can snap to
                for e in self.pad_end_points().into_iter().filter(|e| e.dist(w) * (self.zoom as f64) < 60.0) {
                    painter.circle_stroke(self.to_screen(rect, e), 4.0, Stroke::new(1.0, Color32::from_rgba_unmultiplied(90, 230, 120, 170)));
                }
            }
            let ctrl = resp.ctx.input(|i| i.modifiers.command);
            self.ctrl_down = ctrl;
            let near = self.snap_object(w);
            let mut on_object = false;
            if matches!(self.tool, Tool::Track | Tool::Via | Tool::Measure)
                && let Some(c) = near {
                    // snapped onto something that is already there: a green ring says so
                    p = c;
                    on_object = true;
                    painter.circle_stroke(self.to_screen(rect, c), 9.0, Stroke::new(2.0, Color32::from_rgb(90, 230, 120)));
                }
            p = self.track_guides(&resp.ctx, painter, rect, w, p, near, on_object);
            sp = Some(p);
            self.measure_hover = Some(p);
            self.draw_cursor(painter, rect, p);

            if resp.drag_started_by(egui::PointerButton::Primary) && self.tool == Tool::Select && self.gdrag.is_none() && self.vdrag.is_none()
                && let Some(o) = resp.ctx.input(|i| i.pointer.press_origin())
                && let Some(h) = self.zone_handle_at(self.to_world(rect, o)) {
                    self.start_vertex_drag(h);
                }
            if self.vdrag.is_some() && resp.dragged_by(egui::PointerButton::Primary) {
                self.drag_vertex(p);
            }
            if resp.drag_started_by(egui::PointerButton::Primary) && self.tool == Tool::Select && !ctrl && self.multi.len() > 1 && self.boxsel.is_none() && self.vdrag.is_none()
                && self.hit_test(w).is_some_and(|h| self.multi.contains(&h) && !self.is_locked_item(&h)) {
                    self.checkpoint();
                    self.gdrag = Some(GroupDrag { anchor: p, orig: self.board.clone(), items: self.multi.clone() });
                }
            if let Some(g) = self.gdrag.take()
                && resp.dragged_by(egui::PointerButton::Primary) {
                    self.move_group(&g, p.x - g.anchor.x, p.y - g.anchor.y);
                    self.gdrag = Some(g);
                }
            if resp.drag_started_by(egui::PointerButton::Primary) && self.tool == Tool::Select && !ctrl && self.gdrag.is_none() && self.multi.len() <= 1
                && let Some(Item::Part(i)) = self.hit_test(w)
                && !self.is_locked_item(&Item::Part(i)) {
                    self.checkpoint();
                    let part = &self.board.parts[i];
                    self.drag_part = Some((part.refdes.clone(), Point::new(p.x - part.pos.x, p.y - part.pos.y)));
                    self.selected = Some(Item::Part(i));
                    self.multi.clear();
                }
            // a part's designator on the silkscreen: grab it where the pointer pressed, move it freely (not on the grid)
            if resp.drag_started_by(egui::PointerButton::Primary) && self.tool == Tool::Select && !ctrl && self.gdrag.is_none() && self.multi.len() <= 1 && self.boxsel.is_none()
                && let Some(o) = resp.ctx.input(|i| i.pointer.press_origin())
                && let w0 = self.to_world(rect, o)
                && let Some(Item::Label(i)) = self.hit_test(w0)
                && let Some(t) = self.board.texts.get(i) {
                    let grab = Point::new(w0.x - t.pos.x, w0.y - t.pos.y);
                    self.drag_label = Some((t.refdes.clone(), grab));
                    self.selected = Some(Item::Label(i));
                    self.multi.clear();
                    self.checkpoint();
                }
            if let Some((r, grab)) = self.drag_label.clone()
                && resp.dragged_by(egui::PointerButton::Primary) {
                    self.board.move_label(&r, Point::new(w.x - grab.x, w.y - grab.y));
                }
            // a free text: the same, freely
            if resp.drag_started_by(egui::PointerButton::Primary) && self.tool == Tool::Select && !ctrl && self.gdrag.is_none() && self.multi.len() <= 1 && self.boxsel.is_none() && self.drag_label.is_none()
                && let Some(o) = resp.ctx.input(|i| i.pointer.press_origin())
                && let w0 = self.to_world(rect, o)
                && let Some(Item::Text(i)) = self.hit_test(w0)
                && let Some(t) = self.board.texts.get(i) {
                    self.drag_text = Some((i, Point::new(w0.x - t.pos.x, w0.y - t.pos.y)));
                    self.selected = Some(Item::Text(i));
                    self.multi.clear();
                    self.checkpoint();
                }
            if let Some((i, grab)) = self.drag_text
                && resp.dragged_by(egui::PointerButton::Primary)
                && let Some(t) = self.board.texts.get_mut(i) {
                    t.pos = Point::new(w.x - grab.x, w.y - grab.y);
                }
            if self.track_drag_on && !ctrl && resp.drag_started_by(egui::PointerButton::Primary) && self.tool == Tool::Select && self.gdrag.is_none() && self.multi.len() <= 1 && self.boxsel.is_none()
                // the pointer has already moved a few pixels when the drag is recognised: look where it was pressed
                && let Some(o) = resp.ctx.input(|i| i.pointer.press_origin())
                && let w0 = self.to_world(rect, o)
                && let Some(Item::Track(i)) = self.hit_test(w0) {
                    self.start_track_drag(i, Point::new(snap(w0.x, self.grid), snap(w0.y, self.grid)));
                }
            if self.seg_drag.is_some() && resp.dragged_by(egui::PointerButton::Primary) {
                self.update_track_drag(p);
            }
            if let Some((r, off)) = self.drag_part.clone()
                && resp.dragged_by(egui::PointerButton::Primary)
                    && let Some(rot) = self.board.parts.iter().find(|q| q.refdes == r).map(|q| q.rot) {
                        self.board.place_part(&r, Point::new(p.x - off.x, p.y - off.y), rot);
                    }
            if resp.clicked_by(egui::PointerButton::Primary) {
                self.click(p);
            }
            if resp.double_clicked() && matches!(self.tool, Tool::OutlinePoly | Tool::Zone | Tool::Keepout) {
                self.finish_polygon();
            }
            // a double click on an edge of a shape of the selected pour puts a corner there
            if resp.double_clicked() && self.tool == Tool::Select
                && self.zone_handle_at(w).is_none()
                && let Some((zone, shape, vert, at)) = self.zone_edge_at(w) {
                    self.insert_zone_vertex(zone, shape, vert, at);
                }
            let layer = i18n::tr_dyn(&self.side.label());
            self.status = format!("X {:.2}  Y {:.2} mm   [{layer}]", p.x, p.y);
        }
        if resp.drag_stopped() {
            self.vdrag = None;
            self.finish_track_drag();
            self.drag_part = None;
            self.drag_label = None;
            self.drag_text = None;
            self.gdrag = None;
        }
        // while a shape is drawn, the right click opens a menu (line / arc / ..., the last corner back, close, cancel), like a drafting program
        let drawing = matches!(self.tool, Tool::OutlinePoly | Tool::Zone | Tool::Keepout) && (!self.poly.is_empty() || self.pending.is_some() || self.arc_mid.is_some());
        if drawing {
            resp.context_menu(|ui| self.polygon_menu(ui));
        } else {
            // on a corner or an edge of a shape of the selected pour: a menu (a corner, a line or an arc, add or take away)
            if resp.secondary_clicked() && self.tool == Tool::Select {
                let at = resp.hover_pos().map(|pos| self.to_world(rect, pos));
                self.note_at = at;
                self.vmenu = at.and_then(|w| self.zone_edit_target(w));
                self.net_menu = if self.vmenu.is_none() { at.and_then(|w| self.net_under(w)) } else { None };
                // with something selected (and not on a corner of the selected pour) the right click lets the selection go, as Esc:
                // the menu of the spot (a note, the net) comes with nothing selected
                if self.vmenu.is_none() && (self.selected.is_some() || !self.multi.is_empty()) {
                    self.note_at = None;
                    self.net_menu = None;
                    self.leave_tool();
                }
            }
            if self.tool == Tool::Select && self.vmenu.is_some() {
                resp.context_menu(|ui| self.zone_edit_menu(ui));
            } else if self.tool == Tool::Select && self.net_menu.is_some() {
                resp.context_menu(|ui| self.net_menu_ui(ui));
            } else if self.tool == Tool::Select && self.note_at.is_some() {
                // an empty spot: a review note there
                resp.context_menu(|ui| {
                    if ui.button(i18n::tr("ここに付箋を置く")).on_hover_text(i18n::tr("この場所にコメント (付箋) を置きます。返事を付けたり、解決済みにしたりできます。ファイルに保存されます")).clicked()
                        && let Some(p) = self.note_at
                    {
                        self.checkpoint();
                        crate::notes_ui::add(&mut self.board.notes, &mut self.notes_ui, p.x, p.y, 0);
                        ui.close();
                    }
                });
            } else if resp.clicked_by(egui::PointerButton::Secondary) {
                self.leave_tool();
            }
        }
        sp
    }

    /// The right click, AutoCAD style: it confirms what is being drawn (ends the track; closes a
    /// polygon of three or more points, drops a shorter one) and the tool stays; with nothing in
    /// progress it returns to the Select tool, and in the Select tool it lets the selection go. Returns whether anything happened.
    pub(super) fn leave_tool(&mut self) -> bool {
        if !self.trunk_pads.is_empty() {
            self.trunk_pads.clear();
            self.trunk_note = None;
            self.status = "幹の選びを取り消しました (もう一度右クリックで選択ツールに戻ります)".into();
            return true;
        }
        if matches!(self.tool, Tool::OutlinePoly | Tool::Zone | Tool::Keepout) && (self.arc_mid.take().is_some() || self.pending.take().is_some()) {
            self.status = "円弧・円・長方形の途中の点を取り消しました (もう一度右クリックで、描きかけの多角形を確定します)".into();
            return true;
        }
        if self.pending.take().is_some() {
            self.status = "配線を確定しました (もう一度右クリックで選択ツールに戻ります)".into();
            return true;
        }
        if !self.poly.is_empty() {
            if self.poly.len() >= 3 && matches!(self.tool, Tool::OutlinePoly | Tool::Zone | Tool::Keepout) {
                self.finish_polygon();
            } else {
                self.poly.clear();
                self.poly_verts.clear();
                self.status = "多角形の入力を取り消しました".into();
            }
            return true;
        }
        if self.tool == Tool::Measure && self.measure.take().is_some() {
            self.status = "測った距離を消しました".into();
            return true;
        }
        if self.tool == Tool::Select {
            // with nothing drawn: the selection let go (as Esc)
            if self.selected.is_some() || !self.multi.is_empty() {
                self.selected = None;
                self.multi.clear();
                self.status = i18n::tr("選択を解除しました").to_string();
                return true;
            }
            return false;
        }
        self.tool = Tool::Select;
        self.status = "選択ツールに戻りました".into();
        true
    }
}
