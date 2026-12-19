//! The cross references beside the net labels and the ports (候補 Y3, Altium's Cross Reference): with several sheets, the names
//! of the other sheets the net goes on to ("→ 電源"), small and faint under the label, after a port's flag. A click on one opens
//! that sheet. They are drawn with the labels, so the SVG and PDF exports carry them as well (a printed sheet says where a line goes).
//! Which sheets: `Schematic::label_cross_refs` and `port_parents` (`sch-core/src/sheets.rs`).

use super::*;

/// One cross reference on the screen: where its text is, and the sheets it names.
pub(super) struct CrossRef {
    pub at: Pos2,
    pub align: Align2,
    pub text: String,
    pub sheets: Vec<usize>,
}

impl SchEditor {
    fn cross_ref_font(&self, painter: &egui::Painter) -> FontId {
        let f = self.main_font(painter);
        FontId::new(f.size * 0.8, f.family)
    }

    fn sheet_list(&self, sheets: &[usize]) -> String {
        sheets.iter().map(|&k| self.sch.sheet_name(k)).collect::<Vec<_>>().join("・")
    }

    /// The cross references of the sheet shown, placed on the screen. None with one sheet.
    pub(super) fn cross_refs(&self, rect: Rect) -> Vec<CrossRef> {
        if self.sch.sheet_count() < 2 {
            return vec![];
        }
        let mut out = vec![];
        for (l, sheets) in self.sch.labels.iter().zip(self.sch.label_cross_refs()) {
            if sheets.is_empty() {
                continue;
            }
            // under the name (after it, the pin voltages may sit)
            let p = self.to_screen(rect, (l.pos.0 as f32, l.pos.1 as f32));
            out.push(CrossRef { at: p + Vec2::new(5.0, 3.0), align: Align2::LEFT_TOP, text: format!("→ {}", self.sheet_list(&sheets)), sheets });
        }
        let parents = self.sch.port_parents();
        if !parents.is_empty() {
            for port in &self.sch.ports {
                // under the flag (`draw_ports`: 8 px above and below the point); on the left pin of a part the flag lies over the
                // part, so the free side is left of the point
                let p = self.to_screen(rect, (port.pos.0 as f32, port.pos.1 as f32));
                let text = format!("← {}", self.sheet_list(&parents));
                let left = self.sch.components.iter().any(|c| c.pins().iter().any(|q| q.1 == port.pos) && super::draw::pin_left_of_body(c, port.pos));
                let (at, align) = if left { (p - Vec2::new(4.0, 0.0), Align2::RIGHT_CENTER) } else { (p + Vec2::new(6.0, 10.0), Align2::LEFT_TOP) };
                out.push(CrossRef { at, align, text, sheets: parents.clone() });
            }
        }
        out
    }

    pub(super) fn draw_cross_refs(&self, painter: &egui::Painter, rect: Rect) {
        let col = crate::canvas_theme::col(crate::canvas_theme::Role::NetLabel).gamma_multiply(0.7);
        let font = self.cross_ref_font(painter);
        for r in self.cross_refs(rect) {
            painter.text(r.at, r.align, &r.text, font.clone(), col);
        }
    }

    /// The cross references as links: hovering names the sheets, a click opens the first (one sheet each when several: the
    /// pointer's place along the text picks it). True when a sheet was opened (the rest of the frame is of the old sheet).
    pub(super) fn cross_ref_links(&mut self, ui: &mut egui::Ui, painter: &egui::Painter, rect: Rect) -> bool {
        let font = self.cross_ref_font(painter);
        let mut go = None;
        for (i, r) in self.cross_refs(rect).into_iter().enumerate() {
            let galley = painter.layout_no_wrap(r.text.clone(), font.clone(), Color32::BLACK);
            let area = r.align.anchor_size(r.at, galley.size());
            if !rect.intersects(area) {
                continue;
            }
            let resp = ui.interact(area, ui.id().with(("cross_ref", i)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
            let resp = resp.on_hover_text(i18n::trf!("同じネットが続くシート: {}。クリックでそのシートを開きます", self.sheet_list(&r.sheets)));
            if resp.hovered() {
                painter.line_segment([area.left_bottom(), area.right_bottom()], egui::Stroke::new(1.0, crate::canvas_theme::col(crate::canvas_theme::Role::NetLabel)));
            }
            if resp.clicked() {
                // several sheets: the one whose name is under the pointer (the names share the width in turn)
                let x = resp.interact_pointer_pos().map_or(0.0, |p| ((p.x - area.left()) / area.width().max(1.0)).clamp(0.0, 0.999));
                go = r.sheets.get((x * r.sheets.len() as f32) as usize).or(r.sheets.first()).copied();
            }
        }
        let Some(k) = go else { return false };
        self.go_to_sheet(k);
        true
    }

    /// Open sheet `k` as its tab does (out of the hierarchy's trail).
    pub(super) fn go_to_sheet(&mut self, k: usize) {
        self.show_sheet(k);
        self.sheet_trail.clear();
        self.path_trail.clear();
        self.sheet_path.clear();
        self.refresh_erc();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_label_on_two_sheets_says_where_it_goes() {
        let mut e = SchEditor::default();
        e.sch.labels.push(sch_core::Label { pos: (10, 10), text: "VIN".into() });
        e.sch.add_sheet();
        e.sch.labels.push(sch_core::Label { pos: (20, 20), text: "VIN".into() });
        e.sch.rename_sheet(0, "電源");
        let ctx = egui::Context::default();
        let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0));
        // the fonts are there from the second pass
        ctx.run_ui(egui::RawInput::default(), |_| {}).textures_delta.clear();
        ctx.run_ui(egui::RawInput::default(), |_| {
            let refs = e.cross_refs(rect);
            assert_eq!(refs.len(), 1);
            assert_eq!((refs[0].text.as_str(), refs[0].sheets.clone()), ("→ 電源", vec![0]));
            e.go_to_sheet(0);
            assert_eq!(e.sch.active_sheet, 0);
            assert_eq!(e.cross_refs(rect)[0].text, "→ シート2");
        })
        .textures_delta
        .clear();
    }

    /// A click on "→ 電源" opens that sheet (the pointer pressed and let go over the text, as egui sees it).
    #[test]
    fn a_click_on_the_reference_opens_the_sheet() {
        let mut e = SchEditor::default();
        e.sch.labels.push(sch_core::Label { pos: (10, 10), text: "VIN".into() });
        e.sch.add_sheet();
        e.sch.labels.push(sch_core::Label { pos: (20, 20), text: "VIN".into() });
        let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0));
        // the view on the label (it is off the 800 x 600 screen at the first view)
        e.pan = Vec2::new(20.0, 20.0);
        let at = e.cross_refs(rect)[0].at + Vec2::new(8.0, 6.0);
        let ctx = egui::Context::default();
        let button = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        let mut opened = false;
        for events in [vec![], vec![egui::Event::PointerMoved(at)], vec![button(true)], vec![button(false)]] {
            let input = egui::RawInput { screen_rect: Some(rect), events, ..Default::default() };
            ctx.run_ui(input, |ui| {
                let painter = ui.painter_at(rect);
                opened |= e.cross_ref_links(ui, &painter, rect);
            })
            .textures_delta
            .clear();
        }
        assert!(opened);
        assert_eq!(e.sch.active_sheet, 0, "the sheet of the other VIN");
    }
}
