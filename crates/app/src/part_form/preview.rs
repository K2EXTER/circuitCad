use super::*;

impl PartForm {
    /// The right-hand side: the symbol and the footprint drawn to scale, what is wrong, and the save button.
    /// The right column: the symbol, the footprint and what `validate` says about the part.
    pub(super) fn preview_pane(&mut self, ui: &mut egui::Ui, built: &Result<PartDef, String>) {
        let def = match built {
            Ok(d) => d,
            Err(e) => {
                ui.colored_label(crate::theme::error(), i18n::tr_dyn(e));
                return;
            }
        };
        crate::widgets::section_heading(ui, "回路図の記号");
        symbol_preview(ui, def);
        crate::widgets::section_heading(ui, "部品の形 (実寸比)");
        if let Ok(fp) = def.footprint() {
            let dims = if self.tab == FormTab::Package { self.dims_on(&fp) } else { vec![] };
            footprint_preview_with(ui, &fp, &dims, self.dim_hot);
            if let Some(h) = fp.height {
                ui.small(i18n::trf!("本体の高さ {h:.2} mm"));
            }
        }
        let issues: Vec<Issue> = def.validate();
        // what stops the save, then what is only worth a look, each under its own small heading; an "error" here only
        // means "cannot be saved yet" (a blank form starts with some), so it is worded as a to-do. The list takes the
        // rest of the column: the save button is in the bar under both columns and no longer moves with it
        ui.add_space(4.0);
        egui::ScrollArea::vertical().id_salt("part_form_issues").auto_shrink([false, false]).show(ui, |ui| {
            for (error, head, color) in [(true, "保存の前に直すこと", crate::theme::error()), (false, "注意", crate::theme::warn())] {
                let lines: Vec<&Issue> = issues.iter().filter(|i| i.error == error).collect();
                if lines.is_empty() {
                    continue;
                }
                ui.label(egui::RichText::new(i18n::tr(head)).small().strong().color(color));
                for i in lines {
                    ui.horizontal_top(|ui| {
                        ui.colored_label(color, "•");
                        ui.add(egui::Label::new(egui::RichText::new(i18n::tr_dyn(&i.message)).color(color)).wrap());
                    });
                }
            }
        });
    }

    /// The bar under both columns: how many notes there are (the lines are in the right column) and the save button,
    /// always in the same place. Returns the finished part when save is pressed.
    pub(super) fn save_bar(&mut self, ui: &mut egui::Ui, built: &Result<PartDef, String>) -> Option<PartDef> {
        let mut saved = None;
        ui.horizontal(|ui| {
            // the way through the tabs, always at this place
            if let Some((tab, label, tip)) = FORM_TABS.iter().position(|t| t.0 == self.tab).and_then(|k| FORM_TABS.get(k + 1)) {
                if ui.button(i18n::trf!("次へ: {}", i18n::tr(label))).on_hover_text(i18n::tr(tip)).clicked() {
                    self.tab = *tab;
                }
                ui.add_space(crate::theme::SPACE_S);
            }
            self.unchecked_button(ui);
            let def = match built {
                Ok(d) => d,
                Err(_) => {
                    ui.colored_label(crate::theme::error(), i18n::tr("入力に誤りがあります (右の赤い行)"));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        crate::widgets::unless(ui, Some("入力に誤りがあります。右の赤い行を直すと押せます"), egui::Button::new(i18n::tr("保存してライブラリに追加")));
                    });
                    return;
                }
            };
            let issues: Vec<Issue> = def.validate();
            let (errors, notes) = (issues.iter().filter(|i| i.error).count(), issues.iter().filter(|i| !i.error).count());
            if errors > 0 {
                // (what they are is in the right column; a blank form starts with some, so no alarm here)
                let lines: Vec<String> = issues.iter().filter(|i| i.error).map(|i| format!("・{}", i18n::tr_dyn(&i.message))).collect();
                ui.label(i18n::trf!("あと {errors} 件で保存できます")).on_hover_text(lines.join("\n"));
            }
            if notes > 0 {
                ui.colored_label(crate::theme::warn(), i18n::trf!("注意 {notes} 件"));
            }
            if issues.is_empty() {
                ui.colored_label(crate::theme::ok(), i18n::tr("✔ 問題は見つかりません"));
            }
            self.doubles_note(ui);
            let replaces = self.editing() == Some(def.name.as_str());
            let (label, tip) = if replaces {
                ("保存して上書き", "「{}」をこの内容で書き換えます。すでに回路図に置いた部品は、そのままです (新しく置く部品から変わります)。名前を変えて押すと、別の部品として追加します")
            } else {
                ("保存してライブラリに追加", "この部品をライブラリに保存して、すぐに回路図で使えるようにします")
            };
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let why_not = (errors > 0).then_some("直すことが残っています。右の赤い行を直すと押せます");
                if crate::widgets::primary_button(ui, why_not, label).on_hover_text(i18n::tr(tip).replace("{}", &def.name)).clicked() {
                    saved = Some(def.clone());
                }
                if let Some(n) = self.editing().filter(|_| !replaces) {
                    ui.small(i18n::trf!("「{n}」とは別の部品として追加します")).on_hover_text(i18n::tr("名前を変えたので、元の部品は残り、新しい部品が増えます"));
                }
            });
        });
        saved
    }
}

/// The schematic symbol of the part, as it will be drawn on the sheet.
pub(crate) fn symbol_preview(ui: &mut egui::Ui, def: &PartDef) {
    let sym = def.symbol();
    let lines = crate::schematic::symbol_lines(&sym);
    let (resp, painter) = ui.allocate_painter(Vec2::new(ui.available_width().min(370.0), 140.0), Sense::hover());
    let r = resp.rect;
    painter.rect_filled(r, 2.0, Color32::from_rgb(248, 245, 236));
    if lines.is_empty() {
        return;
    }
    let labels = crate::schematic::symbol_pin_labels(&sym);
    // the pin names count too: a transistor's C and E sit at the ends of its leads and were drawn off the box
    let lines_bottom = lines.iter().flat_map(|(a, b)| [a[1], b[1]]).fold(f32::MIN, f32::max);
    let (mut x0, mut x1, mut y0, mut y1) = (f32::MAX, f32::MIN, f32::MAX, f32::MIN);
    for (a, b) in lines.iter().map(|(a, b)| (a, b)).chain(labels.iter().map(|(_, p)| (p, p))) {
        for p in [a, b] {
            x0 = x0.min(p[0]);
            x1 = x1.max(p[0]);
            y0 = y0.min(p[1]);
            y1 = y1.max(p[1]);
        }
    }
    // room for a label above the top end and below the bottom end (labels sit outside the lead ends)
    let scale = ((r.width() - 40.0) / (x1 - x0).max(1.0)).min((r.height() - 44.0) / (y1 - y0).max(1.0)).min(26.0);
    let c = r.center();
    let to = |p: [f32; 2]| Pos2::new(c.x + (p[0] - (x0 + x1) / 2.0) * scale, c.y + (p[1] - (y0 + y1) / 2.0) * scale);
    for (a, b) in &lines {
        painter.line_segment([to(*a), to(*b)], Stroke::new(1.6, Color32::from_rgb(120, 30, 30)));
    }
    let painter = painter.with_clip_rect(r);
    if let Some(art) = sym.art.as_ref().filter(|_| sym.has_art()) {
        for (text, at, size) in art.texts() {
            painter.text(to(at), Align2::CENTER_CENTER, text, FontId::proportional((size * scale).clamp(7.0, 24.0)), Color32::from_rgb(120, 30, 30));
        }
    }
    let labels = if sym.art.as_ref().is_some_and(|a| a.no_names) { vec![] } else { labels };
    for (name, p) in labels {
        // a pin at the bottom end (a transistor's E) gets its name under the lead, not over it
        // (the label point sits 0.2 above the pin tip, see `symbol_pin_labels`)
        let tip = [p[0], p[1] + 0.2];
        let (at, align) = if tip[1] >= lines_bottom - 1e-3 { (tip, Align2::CENTER_TOP) } else { (p, Align2::CENTER_BOTTOM) };
        painter.text(to(at), align, name, FontId::proportional(11.0), Color32::from_gray(70));
    }
}

pub(crate) fn footprint_preview(ui: &mut egui::Ui, fp: &pcb_core::footprints::Footprint) {
    footprint_preview_with(ui, fp, &[], None);
}

/// The same with the form's dimensions round the part (`pkg_dims.rs`); `hot` is the one whose box is pointed at.
fn footprint_preview_with(ui: &mut egui::Ui, fp: &pcb_core::footprints::Footprint, dims: &[super::pkg_dims::Dim], hot: Option<datasheet_view::Target>) {
    // room round the part for the dimensions of the pad under the pointer (above, to the right, the pitch below)
    let (resp, painter) = ui.allocate_painter(Vec2::new(ui.available_width().min(420.0), 230.0), Sense::hover());
    let r = resp.rect;
    painter.rect_filled(r, 2.0, Color32::from_rgb(18, 22, 18));
    let (mut x0, mut x1, mut y0, mut y1) = (f64::MAX, f64::MIN, f64::MAX, f64::MIN);
    for p in &fp.pads {
        let (w, h) = p.shape.size();
        x0 = x0.min(p.pos.x - w / 2.0);
        x1 = x1.max(p.pos.x + w / 2.0);
        y0 = y0.min(p.pos.y - h / 2.0);
        y1 = y1.max(p.pos.y + h / 2.0);
    }
    for l in &fp.silk {
        for q in [l.a, l.b] {
            x0 = x0.min(q.x);
            x1 = x1.max(q.x);
            y0 = y0.min(q.y);
            y1 = y1.max(q.y);
        }
    }
    for h in &fp.holes {
        let (a, b) = pcb_core::slot_ends(h.pos, h.drill, h.slot, h.slot_v);
        x0 = x0.min(a.x.min(b.x) - h.drill / 2.0);
        x1 = x1.max(a.x.max(b.x) + h.drill / 2.0);
        y0 = y0.min(a.y.min(b.y) - h.drill / 2.0);
        y1 = y1.max(a.y.max(b.y) + h.drill / 2.0);
    }
    let scale = ((r.width() as f64 - 120.0) / (x1 - x0).max(0.1)).min((r.height() as f64 - 100.0) / (y1 - y0).max(0.1)) as f32;
    let c = r.center();
    let to = |x: f64, y: f64| Pos2::new(c.x + ((x - (x0 + x1) / 2.0) as f32) * scale, c.y - ((y - (y0 + y1) / 2.0) as f32) * scale);
    for p in &fp.pads {
        let (w, h) = p.shape.size();
        let ctr = to(p.pos.x, p.pos.y);
        let size = Vec2::new(w as f32 * scale, h as f32 * scale);
        let col = if p.pin == "1" { Color32::from_rgb(240, 120, 60) } else { crate::theme::error() };
        match p.shape {
            pcb_core::PadShape::Circle { .. } => {
                painter.circle_filled(ctr, size.x / 2.0, col);
            }
            _ => {
                painter.rect_filled(Rect::from_center_size(ctr, size), p.shape.corner_radius() as f32 * scale, col);
            }
        }
        if let Some(d) = p.drill {
            let (a, b) = pcb_core::slot_ends(p.pos, d, p.slot, p.slot_v);
            crate::board_editor::capsule(&painter, to(a.x, a.y), to(b.x, b.y), d as f32 * scale / 2.0, Color32::from_rgb(18, 22, 18), None);
        }
        painter.text(ctr, Align2::CENTER_CENTER, &p.pin, FontId::proportional(11.0), Color32::WHITE);
    }
    // holes of the part (no copper): an outline only
    for h in &fp.holes {
        let (a, b) = pcb_core::slot_ends(h.pos, h.drill, h.slot, h.slot_v);
        crate::board_editor::capsule(&painter, to(a.x, a.y), to(b.x, b.y), h.drill as f32 * scale / 2.0, Color32::TRANSPARENT, Some(Stroke::new(1.5, Color32::LIGHT_GRAY)));
    }
    // the body outline and orientation mark (silkscreen)
    for l in &fp.silk {
        painter.line_segment([to(l.a.x, l.a.y), to(l.b.x, l.b.y)], Stroke::new(1.3, Color32::from_gray(235)));
    }
    // the pad under the pointer: its dimensions, and the pitch to the nearest pad in its row or column
    let hovered = resp.hover_pos().and_then(|m| {
        fp.pads.iter().position(|p| {
            let (w, h) = p.shape.size();
            Rect::from_center_size(to(p.pos.x, p.pos.y), Vec2::new(w as f32 * scale, h as f32 * scale)).expand(2.0).contains(m)
        })
    });
    if let Some(k) = hovered {
        let p = &fp.pads[k];
        let ctr = to(p.pos.x, p.pos.y);
        let toward: Vec<Vec2> = fp.pads.iter().enumerate().filter(|(i, _)| *i != k).map(|(_, q)| to(q.pos.x, q.pos.y) - ctr).filter(|v| v.length() > 1e-3).map(|v| v.normalized()).collect();
        let painter = painter.with_clip_rect(r);
        pitch_dim(&painter, fp, k, &to);
        crate::board_editor::pad_dims::draw(&painter, ctr, scale, &p.shape, p.drill, &toward);
    } else if !dims.is_empty() {
        super::pkg_dims::draw_dims(&painter.with_clip_rect(r), dims, hot, Rect::from_two_pos(to(x0, y0), to(x1, y1)), &to);
    } else if !fp.pads.is_empty() {
        painter.text(r.left_bottom() + Vec2::new(6.0, -4.0), Align2::LEFT_BOTTOM, i18n::tr("パッドにカーソルを合わせると寸法"), FontId::proportional(11.0), Color32::from_gray(140));
    }
    painter.rect_stroke(r, 2.0, Stroke::new(1.0, Color32::from_gray(80)), egui::StrokeKind::Inside);
}

/// The distance between the centres of pad `k` and the nearest pad in its row (a dimension below the two) or in its column (to the
/// left), whichever is nearer: the pitch, as a drawing gives it.
fn pitch_dim(painter: &egui::Painter, fp: &pcb_core::footprints::Footprint, k: usize, to: &dyn Fn(f64, f64) -> Pos2) {
    use crate::board_editor::pad_dims::{dim_line, mm, text};
    let p = &fp.pads[k];
    let nearest = |row: bool| {
        fp.pads
            .iter()
            .enumerate()
            .filter(|(i, q)| *i != k && if row { (q.pos.y - p.pos.y).abs() < 1e-3 } else { (q.pos.x - p.pos.x).abs() < 1e-3 })
            .map(|(_, q)| q)
            .min_by(|a, b| a.pos.dist(p.pos).total_cmp(&b.pos.dist(p.pos)))
    };
    let stroke = Stroke::new(1.2, Color32::from_rgb(120, 175, 235));
    // the nearer of the two (in a DIP the next pin down the row of pins, not the one across)
    let (row, col) = (nearest(true), nearest(false));
    let use_row = match (row, col) {
        (Some(a), Some(b)) => a.pos.dist(p.pos) <= b.pos.dist(p.pos) + 1e-9,
        (r, _) => r.is_some(),
    };
    if let Some(q) = row.filter(|_| use_row) {
        let (a, b) = (to(p.pos.x, p.pos.y), to(q.pos.x, q.pos.y));
        // below both pads
        let low = [p, q].iter().map(|t| to(t.pos.x, t.pos.y - t.shape.size().1 / 2.0).y).fold(f32::MIN, f32::max);
        let y = low + 16.0;
        for e in [a, b] {
            painter.line_segment([e, Pos2::new(e.x, y + 4.0)], stroke);
        }
        dim_line(painter, Pos2::new(a.x.min(b.x), y), Pos2::new(a.x.max(b.x), y));
        text(painter, Pos2::new((a.x + b.x) / 2.0, y + 3.0), Align2::CENTER_TOP, &mm((q.pos.x - p.pos.x).abs()), 0.0);
    } else if let Some(q) = col {
        let (a, b) = (to(p.pos.x, p.pos.y), to(q.pos.x, q.pos.y));
        // left of both pads
        let left = [p, q].iter().map(|t| to(t.pos.x - t.shape.size().0 / 2.0, t.pos.y).x).fold(f32::MAX, f32::min);
        let x = left - 16.0;
        for e in [a, b] {
            painter.line_segment([e, Pos2::new(x - 4.0, e.y)], stroke);
        }
        dim_line(painter, Pos2::new(x, a.y.min(b.y)), Pos2::new(x, a.y.max(b.y)));
        text(painter, Pos2::new(x - 3.0, (a.y + b.y) / 2.0), Align2::CENTER_BOTTOM, &mm((q.pos.y - p.pos.y).abs()), -std::f32::consts::FRAC_PI_2);
    }
}
