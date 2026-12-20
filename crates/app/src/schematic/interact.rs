//! Mouse interaction on the sheet: rubber-band selection, dragging parts and clicks of the active tool.

use super::*;

impl SchEditor {
    pub(super) fn box_selection(&mut self, ui: &egui::Ui, resp: &egui::Response, rect: Rect, painter: &egui::Painter) {
        // rubber-band selection: left drag = fully enclosed, right drag = anything touched
        if self.tool == Tool::Select && !self.noise_pick {
            let origin = ui.input(|i| i.pointer.press_origin());
            for (btn, crossing) in [(egui::PointerButton::Primary, false), (egui::PointerButton::Secondary, true)] {
                if resp.drag_started_by(btn) && self.drag.is_none() && self.gdrag.is_none()
                    && let Some(o) = origin {
                        let g0 = self.to_grid(rect, o);
                        // a left drag that starts on a part moves it instead (below)
                        if crossing || self.comp_at(g0).is_none() {
                            self.boxsel = Some(BoxSel { start: g0, crossing });
                        }
                    }
            }
            if let Some(b) = &self.boxsel {
                let cur = ui.input(|i| i.pointer.latest_pos()).map(|p| self.to_grid(rect, p)).unwrap_or(b.start);
                let (p0, p1) = (self.to_screen(rect, b.start), self.to_screen(rect, cur));
                let r = Rect::from_two_pos(p0, p1);
                let (fill, line) = if b.crossing {
                    (Color32::from_rgba_unmultiplied(40, 160, 60, 40), Color32::from_rgb(30, 140, 50))
                } else {
                    (Color32::from_rgba_unmultiplied(40, 100, 230, 40), Color32::from_rgb(30, 80, 210))
                };
                painter.rect_filled(r, 0.0, fill);
                painter.rect_stroke(r, 0.0, Stroke::new(1.2, line), egui::StrokeKind::Inside);
                if resp.drag_stopped() {
                    let (start, crossing) = (b.start, b.crossing);
                    let mut items = self.objects_in_box(start, cur, crossing);
                    if ui.input(|i| i.modifiers.shift) {
                        let mut cur_sel = self.multi.clone();
                        cur_sel.extend(self.selected);
                        for s in items {
                            if !cur_sel.contains(&s) {
                                cur_sel.push(s);
                            }
                        }
                        items = cur_sel;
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

    pub(super) fn handle_drags(&mut self, resp: &egui::Response, g: (f32, f32), snapped: Pt) {
        if resp.drag_started_by(egui::PointerButton::Primary) && self.tool == Tool::Select && !self.noise_pick
            && let Some(i) = self.comp_at(g) {
                if self.multi.len() > 1 && self.multi.contains(&Sel::Comp(i)) {
                    self.start_group_drag(snapped);
                } else {
                    let c = &self.sch.components[i];
                    self.drag = Some((i, (snapped.0 - c.pos.0, snapped.1 - c.pos.1)));
                    self.drag_from = Some(self.sch.clone());
                    self.begin_stretch(&[i]);
                    self.selected = Some(Sel::Comp(i));
                    self.multi.clear();
                }
            }
        if self.gdrag.is_some() {
            if resp.dragged_by(egui::PointerButton::Primary) {
                self.drag_group_to(snapped);
            } else {
                self.gdrag = None;
                self.end_part_drag();
            }
        }
        if let Some((i, off)) = self.drag {
            if resp.dragged_by(egui::PointerButton::Primary) {
                self.drag_part_to(i, (snapped.0 - off.0, snapped.1 - off.1));
            } else {
                self.drag = None;
                self.end_part_drag();
            }
        }
        if resp.drag_stopped() {
            self.drag = None;
            self.gdrag = None;
            self.end_part_drag();
        }
    }

    /// One frame of a group drag: the selection moves as one piece and always follows the pointer; the parts that land on a part not
    /// being moved are drawn red (`drag_blocked`), and letting go there puts the selection back (`end_part_drag`).
    pub(super) fn drag_group_to(&mut self, snapped: Pt) {
        let Some(gd) = &self.gdrag else { return };
        let (dx, dy) = (snapped.0 - gd.anchor.0, snapped.1 - gd.anchor.1);
        let mv = |p: Pt| (p.0 + dx, p.1 + dy);
        let moved: Vec<usize> = gd.comps.iter().map(|c| c.0).collect();
        let blocked: Vec<usize> = gd
            .comps
            .iter()
            .filter(|&&(i, p)| {
                let c = &self.sch.components[i];
                self.would_overlap(c.kind, comp_extents(c), mv(p), c.rot, &moved)
            })
            .map(|c| c.0)
            .collect();
        if !blocked.is_empty() {
            self.status = DRAG_OVERLAP_MSG.into();
        }
        self.drag_blocked = blocked;
        for &(i, p) in &gd.comps {
            self.sch.components[i].pos = mv(p);
        }
        for &(i, a, b) in &gd.wires {
            self.sch.wires[i].a = mv(a);
            self.sch.wires[i].b = mv(b);
        }
        for &(i, p) in &gd.labels {
            self.sch.labels[i].pos = mv(p);
        }
        for &(i, p) in &gd.ports {
            self.sch.ports[i].pos = mv(p);
        }
        for &(i, a, b) in &gd.buses {
            self.sch.buses[i].a = mv(a);
            self.sch.buses[i].b = mv(b);
        }
        let selected_wires: Vec<usize> = gd.wires.iter().map(|w| w.0).collect();
        self.apply_stretch(&selected_wires);
    }

    /// One frame of a part drag: the part always follows the pointer (net labels and ports on its pins go along); on another part it
    /// is drawn red, and letting go there puts it back (`end_part_drag`).
    pub(super) fn drag_part_to(&mut self, i: usize, np: Pt) {
        let c = &self.sch.components[i];
        let blocked = self.would_overlap(c.kind, comp_extents(c), np, c.rot, &[i]);
        if blocked {
            self.status = DRAG_OVERLAP_MSG.into();
        }
        self.drag_blocked = if blocked { vec![i] } else { vec![] };
        let (dx, dy) = (np.0 - c.pos.0, np.1 - c.pos.1);
        let carried = self.attached_labels(i);
        let carried_ports = self.attached_ports(i);
        self.sch.components[i].pos = np;
        for l in carried {
            let p = &mut self.sch.labels[l].pos;
            *p = (p.0 + dx, p.1 + dy);
        }
        for k in carried_ports {
            let p = &mut self.sch.ports[k].pos;
            *p = (p.0 + dx, p.1 + dy);
        }
        self.apply_stretch(&[]);
    }

    /// The part drag is over: let go on top of another part, everything goes back to where the drag began (the drag leaves no
    /// undo step: the sheet is as it was).
    pub(super) fn end_part_drag(&mut self) {
        let from = self.drag_from.take();
        if !std::mem::take(&mut self.drag_blocked).is_empty()
            && let Some(s) = from
        {
            self.sch = s;
            self.stretch = None;
            self.status = i18n::tr("部品が重なる所では離せないので、元の場所に戻しました").to_string();
        }
    }

    pub(super) fn handle_clicks(&mut self, ui: &egui::Ui, resp: &egui::Response, g: (f32, f32), snapped: Pt) {
        if self.repair_probing() {
            // the virtual meter: a click measures the built board at that net
            if resp.clicked_by(egui::PointerButton::Primary) {
                self.repair_probe(snapped);
            }
        } else if self.noise_pick {
            if resp.clicked_by(egui::PointerButton::Primary) {
                let shift = ui.input(|i| i.modifiers.shift);
                self.pick_noise_node(g, snapped, shift);
            }
        } else if resp.clicked_by(egui::PointerButton::Primary) {
            match self.tool {
                Tool::Select => {
                    self.multi.clear();
                    self.selected = self.pick(g);
                }
                Tool::Place => {
                    let lib = self.place_lib.and_then(|k| self.library.get(k)).cloned();
                    let (kind, ext) = match &lib {
                        Some(d) => (Kind::Custom, sym_extents(&d.symbol())),
                        None => (self.place, extents(self.place)),
                    };
                    if self.would_overlap(kind, ext, snapped, self.rot, &[]) {
                        self.status = OVERLAP_MSG.into();
                    } else {
                        match lib {
                            Some(d) => {
                                self.sch.add_custom(d.symbol(), &d.default_value(), &d.footprint_name(), snapped, self.rot);
                            }
                            None => {
                                self.sch.add(self.place, snapped, self.rot);
                            }
                        }
                    }
                }
                Tool::Wire => match self.pending.take() {
                    None => self.pending = Some(snapped),
                    Some(a) => {
                        self.add_wire(a, snapped);
                        self.pending = Some(snapped);
                    }
                },
                Tool::Bus => match self.pending.take() {
                    None => self.pending = Some(snapped),
                    Some(a) => {
                        self.add_bus(a, snapped);
                        self.pending = Some(snapped);
                    }
                },
                Tool::Label => {
                    if let (Some(dir), true) = (self.label_port, self.sch.sheet_count() > 1) {
                        self.place_port(snapped, dir);
                    } else if let Some(text) = self.next_label(snapped) {
                        self.sch.labels.push(Label { pos: snapped, text });
                    }
                }
            }
        }
        if resp.double_clicked() && matches!(self.tool, Tool::Wire | Tool::Bus) {
            self.pending = None;
        }
        // a double click on a sheet symbol opens the sheet it stands for
        if resp.double_clicked() && self.tool == Tool::Select {
            if let Some((sub, via)) = self.comp_at(g).and_then(|i| self.sch.components[i].sub.as_ref().map(|s| (s.sheet, self.sch.components[i].refdes.clone()))) {
                self.enter_sheet(sub, Some(&via));
            }
        }
        if resp.clicked_by(egui::PointerButton::Secondary) {
            if self.stop_repair_probe() {
                return;
            }
            if self.noise_pick {
                self.noise_pick = false;
                self.z_pick = false;
                self.pz_pick = false;
                self.loop_pick = false;
                self.supply_noise.pick = false;
                self.pick_probe = false;
                self.status = "ノードの選択を終了しました".into();
                return;
            }
            // AutoCAD style: a right click confirms the wire being drawn; with nothing in progress it returns to the Select tool
            if self.leave_tool() {
                return;
            }
            let on_part = self.comp_at(g);
            // in the Select tool with something selected, a right click off the parts lets the selection go (as Esc); the menu of the
            // spot (a note, the net) comes with nothing selected
            if on_part.is_none() && (self.selected.is_some() || !self.multi.is_empty()) {
                self.selected = None;
                self.multi.clear();
                self.status = "選択を解除しました".into();
                return;
            }
            // in the Select tool, right-clicking a part opens its settings window
            if matches!(self.tool, Tool::Select)
                && let Some(i) = on_part
                && let Some(pos) = resp.interact_pointer_pos()
            {
                self.multi.clear();
                self.selected = Some(Sel::Comp(i));
                self.popup_serial += 1;
                self.part_popup = Some((i, pos, self.popup_serial));
            } else if matches!(self.tool, Tool::Select)
                && let Some(pos) = resp.interact_pointer_pos()
            {
                // a wire, pin or label: measure the voltage colours from its net
                self.open_net_menu(snapped, pos);
            }
        }
    }

    /// The right click, AutoCAD style: while a wire is being drawn it confirms (ends) the wire and
    /// the tool stays; with nothing in progress it returns to the Select tool. `false` when it is the
    /// Select tool already, so there is nothing to leave.
    pub(super) fn leave_tool(&mut self) -> bool {
        if self.pending.take().is_some() {
            self.status = "配線を確定しました (もう一度右クリックで選択ツールに戻ります)".into();
            return true;
        }
        if self.tool == Tool::Select {
            return false;
        }
        self.tool = Tool::Select;
        self.status = "選択ツールに戻りました".into();
        true
    }
}
