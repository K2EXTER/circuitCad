//! "記号のピン配置": the box symbol drawn large on the "③ ピン" tab, where a pin is dragged to another side or to another
//! place on its side, and a right click leaves empty places before a pin (to set the supply apart from the signals, as
//! data sheets draw them). Everything is written back into the pin text (side word, order of the lines, `gap=N`), so the
//! table, the paste box and the saved part keep the one form they had.

use super::pintable::{rows_of, text_of, PinRow};
use super::*;
use crate::canvas_theme::{col, Role};
use sch_core::SymLayout;

/// The height of the canvas.
const CANVAS_H: f32 = 380.0;
/// Pixels per grid step the wheel can reach.
const ZOOM: std::ops::RangeInclusive<f32> = 5.0..=90.0;

/// Where a pin dropped at `g` (symbol grid units, y down) goes: the side of the box it is nearest to, and its place
/// among the other pins of that side (0 = before the first one).
pub(super) fn drop_at(lay: &SymLayout, dragged: &str, g: (f32, f32)) -> (PinSide, usize) {
    let (hw, hh) = (lay.hw.max(1) as f32, lay.hh.max(1) as f32);
    let side = if g.0.abs() > hw + 0.5 || g.1.abs() > hh + 0.5 {
        // outside the box: the side it is beyond (the farther one when beyond a corner)
        if g.0.abs() - hw >= g.1.abs() - hh {
            if g.0 < 0.0 { PinSide::Left } else { PinSide::Right }
        } else if g.1 < 0.0 {
            PinSide::Top
        } else {
            PinSide::Bottom
        }
    } else if hw - g.0.abs() <= hh - g.1.abs() {
        if g.0 < 0.0 { PinSide::Left } else { PinSide::Right }
    } else if g.1 < 0.0 {
        PinSide::Top
    } else {
        PinSide::Bottom
    };
    let along = |p: (i32, i32)| if matches!(side, PinSide::Left | PinSide::Right) { p.1 as f32 } else { p.0 as f32 };
    let at = if matches!(side, PinSide::Left | PinSide::Right) { g.1 } else { g.0 };
    let before = lay.pins.iter().filter(|p| p.side == side && p.number != dragged).filter(|p| along(p.tip) < at).count();
    (side, before)
}

fn side_name(s: PinSide) -> &'static str {
    match s {
        PinSide::Left => "left",
        PinSide::Right => "right",
        PinSide::Top => "top",
        PinSide::Bottom => "bottom",
    }
}

/// The rows with every side written out as the symbol draws it now: an automatic side ("前半が左") would move when
/// another pin moves, so the first drag fixes them all where they are.
fn fixed_sides(rows: &mut [PinRow], lay: &SymLayout) {
    for r in rows.iter_mut().filter(|r| r.side.is_empty()) {
        if let Some(p) = lay.pins.iter().find(|p| p.number == r.number) {
            r.side = side_name(p.side).into();
        }
    }
}

/// Moves pin `number` to `side`, before the `before`-th other pin of that side (after the last when there are fewer).
/// The order of the lines is the order on each side, so the row moves in the list. A moved pin starts without a gap.
pub(super) fn move_pin(rows: &mut Vec<PinRow>, lay: &SymLayout, number: &str, side: PinSide, before: usize) {
    fixed_sides(rows, lay);
    let Some(from) = rows.iter().position(|r| r.number == number) else { return };
    let mut row = rows.remove(from);
    row.side = side_name(side).into();
    row.gap = 0;
    let on_side: Vec<usize> = rows.iter().enumerate().filter(|(_, r)| r.side == row.side).map(|(i, _)| i).collect();
    let at = match on_side.get(before) {
        Some(i) => *i,
        None => on_side.last().map_or(rows.len(), |i| i + 1),
    };
    rows.insert(at, row);
}

impl PartForm {
    /// 「役割で並べる」: the pins by what they do (`sch_core::pin_plan`), in the pin table: the sides, the order and the gaps. Not done
    /// for a standard shape (a transistor, a diode).
    pub(super) fn arrange_by_role(&mut self) -> Result<String, String> {
        let rows: Vec<PinRow> = super::pintable::rows_of(&self.pins_text);
        let pins: Vec<sch_core::SymPin> = rows.iter().map(|r| sch_core::SymPin { number: r.number.clone(), name: r.name.clone(), side: PinSide::Left, sim_only: r.sim, gap: 0, kind: r.kind, unit: r.unit }).collect();
        // a standard shape (a transistor, a diode) has its pins where the shape's leads are; only an op amp's follow the same rules
        let fixed = self.to_def().is_ok_and(|d| {
            let s = d.symbol();
            s.is_two_lead_glyph() || sch_core::glyphs::body_glyph(&s).is_some_and(|g| !matches!(g, "opamp" | "comparator"))
        });
        if fixed {
            return Err(i18n::tr("この部品は決まった形の記号 (トランジスタやダイオードなど) で描かれていて、ピンの辺もその形に合わせてあるので、そのままにしました").to_string());
        }
        let plan = sch_core::pin_plan::plan(&pins);
        let word = |s: PinSide| match s {
            PinSide::Left => "left",
            PinSide::Right => "right",
            PinSide::Top => "top",
            PinSide::Bottom => "bottom",
        };
        let new: Vec<PinRow> = plan.iter().map(|p| PinRow { side: word(p.side).into(), gap: p.gap, ..rows[p.from].clone() }).collect();
        // (the same pins in another order: where they came from does not change)
        let from = self.origin_of(super::origin::Field::Pins).cloned();
        self.pins_text = super::pintable::text_of(&new);
        if let Some(o) = from {
            self.set_origin(super::origin::Field::Pins, o);
        }
        let count = |s: PinSide| plan.iter().filter(|p| p.side == s).count();
        Ok(i18n::trf!("ピンを役割で並べました: 上 {} 本・下 {} 本・左 {} 本・右 {} 本。直したいピンはドラッグで動かせます", count(PinSide::Top), count(PinSide::Bottom), count(PinSide::Left), count(PinSide::Right)))
    }

    /// The same from the command line.
    pub fn arrange_pins(&mut self) {
        self.pin_csv_msg = Some(self.arrange_by_role());
    }

    /// The symbol editor of the pin tab.
    pub(super) fn symbol_layout_ui(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new(i18n::tr("記号のピン配置")).strong());
            crate::icons::help(ui, "回路図の記号で、ピンをどの辺のどこに出すかを、絵の上で決めます。ピンをドラッグすると、別の辺や別の順番に動きます (表の行の順番と「向き」も変わります)。ピンを右クリックすると、その前に空きを入れられます (電源ピンを信号から離す、データシートの絵に合わせる など)。ダイオードやトランジスタのような決まった形の記号は、ピンの辺が合わないと箱で描かれます。上の「線」「四角」「円」「円弧」「文字」で、記号の絵を自由に描けます (描くと決まった形の記号の代わりにその絵になります。箱とピンの名前は消せます)");
        });
        self.sym_draw_tools(ui);
        let def = match self.to_def() {
            Ok(d) => d,
            Err(_) => {
                ui.small(i18n::tr("ピン表のまちがいを直すと、ここに記号が出ます"));
                return;
            }
        };
        let sym = def.symbol();
        let lay = sym.layout();
        if lay.pins.is_empty() {
            return;
        }
        // the extent in grid units: the box, the leads (2 units) and room for the numbers, and the drawing (with room to draw
        // beyond it); kept still while dragging
        let (mut ex, mut ey) = (lay.hw as f32 + 3.0, lay.hh as f32 + 3.0);
        if self.sym_draw.tool != symdraw::DrawTool::Pins {
            (ex, ey) = (ex + 2.0, ey + 2.0);
        }
        if let Some(b) = self.sym_art.bounds() {
            ex = ex.max(b.0.abs() + 1.5).max(b.1.abs() + 1.5);
            ey = ey.max(b.2.abs() + 1.5).max(b.3.abs() + 1.5);
        }
        let dragging = ui.input(|i| i.pointer.any_down());
        let (_, ex, _, ey) = self.sym_draw_view((0.0, ex, 0.0, ey), dragging && self.sym_draw.tool != symdraw::DrawTool::Pins);
        // a canvas as the schematic's: its colours and its grid, the wheel zooms about the pointer, a drag on an empty place (or the
        // middle button) moves it
        let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), CANVAS_H), Sense::hover());
        self.sym_draw.canvas = rect;
        let c = rect.center();
        let fit = ((rect.width() - 40.0) / (2.0 * ex)).min((rect.height() - 50.0) / (2.0 * ey)).clamp(6.0, 34.0);
        let (mut scale, mut mid) = self.sym_draw.view.unwrap_or((fit, [0.0, 0.0]));
        let pins_tool = self.sym_draw.tool == symdraw::DrawTool::Pins;
        let back = ui.interact(rect, ui.id().with("sym_pan"), if pins_tool { Sense::drag() } else { Sense::hover() });
        if ui.rect_contains_pointer(rect) {
            let turn = wheel(ui);
            if let Some(q) = ui.input(|i| i.pointer.hover_pos()).filter(|_| turn != 1.0) {
                let new = (scale * turn).clamp(*ZOOM.start(), *ZOOM.end());
                for (m, off) in mid.iter_mut().zip([q.x - c.x, q.y - c.y]) {
                    *m += off / scale - off / new;
                }
                scale = new;
                self.sym_draw.view = Some((scale, mid));
            }
            let pan = ui.input(|i| if i.pointer.middle_down() { i.pointer.delta() } else { Vec2::ZERO }) + if back.dragged_by(egui::PointerButton::Primary) { back.drag_delta() } else { Vec2::ZERO };
            if pan != Vec2::ZERO {
                mid = [mid[0] - pan.x / scale, mid[1] - pan.y / scale];
                self.sym_draw.view = Some((scale, mid));
            }
        }
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 4.0, col(Role::Bg));
        let to = |p: (f32, f32)| Pos2::new(c.x + (p.0 - mid[0]) * scale, c.y + (p.1 - mid[1]) * scale);
        let from = |q: Pos2| ((q.x - c.x) / scale + mid[0], (q.y - c.y) / scale + mid[1]);
        let ink = col(Role::Part);
        let hot_ink = col(Role::Selection);
        // the grid: the schematic's steps, and between them the finer steps the drawing snaps to; the two axes through the middle
        let (g0, g1) = (from(rect.left_top()), from(rect.right_bottom()));
        for (a, b) in [((g0.0, 0.0), (g1.0, 0.0)), ((0.0, g0.1), (0.0, g1.1))] {
            painter.line_segment([to(a), to(b)], Stroke::new(1.0, col(Role::Grid).gamma_multiply(0.5)));
        }
        let mut dots = egui::epaint::Mesh::default();
        let fine = if pins_tool { 1.0 } else { self.sym_draw.snap };
        for (step, size, dim) in [(fine, 1.0, 0.6), (1.0, 2.0, 1.0)] {
            if step * scale < 7.0 {
                continue;
            }
            for x in (g0.0 / step).ceil() as i32..=(g1.0 / step).floor() as i32 {
                for y in (g0.1 / step).ceil() as i32..=(g1.1 / step).floor() as i32 {
                    dots.add_colored_rect(Rect::from_center_size(to((x as f32 * step, y as f32 * step)), Vec2::splat(size)), col(Role::Grid).gamma_multiply(dim));
                }
            }
        }
        painter.add(egui::Shape::mesh(dots));
        if lay.hw > 0 && !sym.art.as_ref().is_some_and(|a| a.no_box) {
            painter.rect_filled(Rect::from_two_pos(to((-lay.hw as f32, -lay.hh as f32)), to((lay.hw as f32, lay.hh as f32))), 0.0, col(Role::PartFill));
        }
        // the symbol as the sheet draws it (a box, or the standard shape of a diode, a transistor ...)
        for (a, b) in crate::schematic::symbol_lines(&sym) {
            painter.line_segment([to((a[0], a[1])), to((b[0], b[1]))], Stroke::new(2.0, ink));
        }
        // a standard shape has no box to write the names in (its body is 0 wide): they go by the lead's end
        let boxed = lay.hw > 0;
        let font = crate::theme::canvas_font(&painter, (scale * 0.62).clamp(9.0, 24.0));
        let small = crate::theme::canvas_font(&painter, (scale * 0.5).clamp(8.0, 18.0));
        let name_ink = col(Role::PartName);
        let mut moved: Option<(String, PinSide, usize)> = None;
        let mut gap_change: Option<(String, i32)> = None;
        for (i, p) in lay.pins.iter().enumerate() {
            let tip = to((p.tip.0 as f32, p.tip.1 as f32));
            let edge = to((p.edge.0 as f32, p.edge.1 as f32));
            // a standard shape's lead ends at its drawing, not at the body's centre (`edge` is the centre when the body
            // is 0 wide): there only the outer part of the lead, one grid step long, is the pin's own
            let inner = if boxed { edge } else { tip + (edge - tip).normalized() * scale };
            let hit = Rect::from_two_pos(tip, inner).expand(scale * 0.7);
            let resp = ui.interact(hit, ui.id().with(("sym_pin", i)), if pins_tool { Sense::click_and_drag() } else { Sense::hover() });
            let hot = resp.hovered() || resp.dragged_by(egui::PointerButton::Primary);
            if boxed || hot {
                painter.line_segment([tip, inner], Stroke::new(if hot { 3.5 } else { 2.0 }, if hot { hot_ink } else { ink }));
            }
            // the end the wires meet: what the pins' tool takes hold of
            painter.circle(tip, if hot { 5.0 } else { 3.5 }, if hot { hot_ink } else { col(Role::Bg) }, Stroke::new(1.5, if hot { hot_ink } else { ink }));
            if hot && pins_tool {
                ui.ctx().set_cursor_icon(if resp.dragged_by(egui::PointerButton::Primary) { egui::CursorIcon::Grabbing } else { egui::CursorIcon::Grab });
            }
            // the name inside the box next to its lead, the number by the lead outside
            let (name_at, name_align, num_align) = match p.side {
                PinSide::Left => (edge + Vec2::new(4.0, 0.0), Align2::LEFT_CENTER, Align2::CENTER_BOTTOM),
                PinSide::Right => (edge - Vec2::new(4.0, 0.0), Align2::RIGHT_CENTER, Align2::CENTER_BOTTOM),
                PinSide::Top => (edge + Vec2::new(0.0, 4.0), Align2::CENTER_TOP, Align2::LEFT_CENTER),
                PinSide::Bottom => (edge - Vec2::new(0.0, 4.0), Align2::CENTER_BOTTOM, Align2::LEFT_CENTER),
            };
            if sym.art.as_ref().is_some_and(|a| a.no_names) {
                // the names are left out of a drawn symbol
            } else if boxed {
                painter.text(name_at, name_align, &p.name, font.clone(), if hot { hot_ink } else { name_ink });
            } else {
                let (at, align) = match p.side {
                    PinSide::Left => (tip - Vec2::new(8.0, 0.0), Align2::RIGHT_CENTER),
                    PinSide::Right => (tip + Vec2::new(8.0, 0.0), Align2::LEFT_CENTER),
                    PinSide::Top => (tip - Vec2::new(0.0, 7.0), Align2::CENTER_BOTTOM),
                    PinSide::Bottom => (tip + Vec2::new(0.0, 7.0), Align2::CENTER_TOP),
                };
                painter.text(at, align, &p.name, font.clone(), if hot { hot_ink } else { name_ink });
            }
            let mid = tip + (inner - tip) / 2.0;
            let num_at = if matches!(p.side, PinSide::Left | PinSide::Right) { mid - Vec2::new(0.0, 2.0) } else { mid + Vec2::new(3.0, 0.0) };
            painter.text(num_at, num_align, &p.number, small.clone(), col(Role::PinNumber));
            let gap = sym.pins.iter().find(|s| s.number == p.number).map_or(0, |s| s.gap);
            if let Some(q) = resp.interact_pointer_pos().filter(|_| resp.dragged_by(egui::PointerButton::Primary)) {
                let (side, before) = drop_at(&lay, &p.number, from(q));
                draw_drop_mark(&painter, &lay, &p.number, side, before, &to);
                // the pin itself, following the pointer, turned to the side it would go to
                let inward = match side {
                    PinSide::Left => Vec2::new(1.0, 0.0),
                    PinSide::Right => Vec2::new(-1.0, 0.0),
                    PinSide::Top => Vec2::new(0.0, 1.0),
                    PinSide::Bottom => Vec2::new(0.0, -1.0),
                };
                painter.line_segment([q, q + inward * 2.0 * scale], Stroke::new(3.0, hot_ink.gamma_multiply(0.7)));
                painter.circle_filled(q, 5.0, hot_ink);
                painter.text(q - inward * 12.0, Align2::CENTER_CENTER, &p.number, small.clone(), hot_ink);
            }
            if let Some(q) = resp.interact_pointer_pos().filter(|_| resp.drag_stopped_by(egui::PointerButton::Primary)) {
                let (side, before) = drop_at(&lay, &p.number, from(q));
                moved = Some((p.number.clone(), side, before));
            }
            if !pins_tool {
                continue;
            }
            let resp = resp.on_hover_text(i18n::trf!("ピン {} ({}): ドラッグで別の辺・順番へ。右クリックで前に空きを入れます", p.number, p.name));
            resp.context_menu(|ui| {
                if ui.button(i18n::tr("この前に空きを1つ入れる")).on_hover_text(i18n::tr("同じ辺で、このピンの前 (左右の辺なら上、上下の辺なら左) に、ピン1本分の空きを入れます")).clicked() {
                    gap_change = Some((p.number.clone(), 1));
                    ui.close();
                }
                if crate::widgets::unless(ui, (!(gap > 0)).then_some("この前に空きはありません"), egui::Button::new(i18n::tr("この前の空きを1つ減らす"))).on_hover_text(i18n::tr("このピンの前に入れた空きを、1つ減らします")).clicked() {
                    gap_change = Some((p.number.clone(), -1));
                    ui.close();
                }
            });
        }
        if let Some(art) = &sym.art {
            symdraw::draw_texts(&painter, art, &to, scale, ink);
        }
        self.sym_draw_canvas(ui, rect, &to, &from, scale);
        let mut rows = rows_of(&self.pins_text);
        let before = rows.clone();
        if let Some((number, side, at)) = moved {
            move_pin(&mut rows, &lay, &number, side, at);
        }
        if let Some((number, d)) = gap_change {
            // an automatic side would move when the box grows: fix them as drawn, like a drag does
            fixed_sides(&mut rows, &lay);
            if let Some(r) = rows.iter_mut().find(|r| r.number == number) {
                r.gap = (r.gap as i32 + d).clamp(0, MAX_GAP as i32) as u8;
            }
        }
        if rows != before {
            self.sym_draw.pin_undo.push(std::mem::replace(&mut self.pins_text, text_of(&rows)));
        }
        // the line at the canvas's foot: what a drag does, and where the pointer is
        let bar = Rect::from_min_max(Pos2::new(rect.left(), rect.bottom() - 22.0), rect.right_bottom());
        painter.rect_filled(bar, 0.0, col(Role::TextChip));
        let line = FontId::proportional(12.0);
        let what = if pins_tool { "ピンをドラッグ = 別の辺・順番へ、右クリック = 空き、ホイール = 拡大、何も無い所をドラッグ = 移動" } else { "ドラッグ = 描く・動かす、Esc = 選ぶ、Delete = 消す、ホイール = 拡大、中ボタン = 移動" };
        painter.text(bar.left_center() + Vec2::new(8.0, 0.0), Align2::LEFT_CENTER, i18n::tr(what), line.clone(), col(Role::Value));
        if let Some(q) = ui.input(|i| i.pointer.hover_pos()).filter(|q| rect.contains(*q)) {
            let g = from(q);
            painter.text(bar.right_center() - Vec2::new(8.0, 0.0), Align2::RIGHT_CENTER, format!("X {:.1}  Y {:.1}", g.0, g.1), line, col(Role::Value));
        }
        ui.painter().rect_stroke(rect, 4.0, ui.visuals().widgets.noninteractive.bg_stroke, egui::StrokeKind::Inside);
        if self.sym_draw.tool != symdraw::DrawTool::Pins || !self.sym_art.is_empty() {
            self.sym_draw_fields(ui);
        }
    }
}

/// How many times larger the wheel makes a canvas this frame (1.0: not turned). Used up here, so that the tab under the canvas does
/// not scroll as well: call it with the pointer over the canvas.
pub(super) fn wheel(ui: &egui::Ui) -> f32 {
    (ui.input_mut(|i| std::mem::take(&mut i.smooth_scroll_delta).y) * 0.004).exp()
}

/// The place a dragged pin would go: a short bar where its lead will be, between the pins it falls between.
fn draw_drop_mark(painter: &egui::Painter, lay: &SymLayout, dragged: &str, side: PinSide, before: usize, to: &dyn Fn((f32, f32)) -> Pos2) {
    let vertical = matches!(side, PinSide::Left | PinSide::Right);
    let along: Vec<f32> = lay.pins.iter().filter(|p| p.side == side && p.number != dragged).map(|p| if vertical { p.tip.1 as f32 } else { p.tip.0 as f32 }).collect();
    let at = match (before.checked_sub(1).and_then(|i| along.get(i)), along.get(before)) {
        (Some(a), Some(b)) => (a + b) / 2.0,
        (Some(a), None) => a + 1.0,
        (None, Some(b)) => b - 1.0,
        (None, None) => 0.0,
    };
    let (hw, hh) = (lay.hw as f32, lay.hh as f32);
    let (a, b) = match side {
        PinSide::Left => ((-hw - 2.0, at), (-hw, at)),
        PinSide::Right => ((hw, at), (hw + 2.0, at)),
        PinSide::Top => ((at, -hh - 2.0), (at, -hh)),
        PinSide::Bottom => ((at, hh), (at, hh + 2.0)),
    };
    painter.line_segment([to(a), to(b)], Stroke::new(3.0, crate::theme::warn()));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every bundled part's pins by what they do: the part stays the same part (its pads, its model's terminals), a standard shape stays
    /// one, and a chip gets its supplies on top and its grounds at the bottom.
    #[test]
    fn arranging_the_bundled_parts_changes_only_the_symbol() {
        let lib = crate::schematic::SchEditor::default().library.clone();
        let (mut done, mut kept) = (0, 0);
        for d in lib.iter().filter(|d| d.symbol_art.is_none() && part_lib::drumfam::member(&d.name).is_none() && part_lib::series::member(&d.name).is_none()) {
            let mut f = PartForm::from_def(d);
            let before = f.to_def().unwrap();
            match f.arrange_by_role() {
                Ok(_) => done += 1,
                Err(_) => {
                    kept += 1;
                    assert_eq!(serde_json::to_value(f.to_def().unwrap()).unwrap(), serde_json::to_value(&before).unwrap(), "{}", d.name);
                    continue;
                }
            }
            let after = f.to_def().unwrap_or_else(|e| panic!("{}: {e}", d.name));
            assert_eq!(serde_json::to_value(&after.package).unwrap(), serde_json::to_value(&before.package).unwrap(), "{}", d.name);
            assert_eq!(after.sim.as_ref().map(|m| &m.pins), before.sim.as_ref().map(|m| &m.pins), "{}", d.name);
            let key = |d: &part_lib::PartDef| {
                let mut v: Vec<_> = d.pins.iter().map(|p| (p.number.clone(), p.name.clone(), p.kind, p.unit, p.sim_only)).collect();
                v.sort_by(|a, b| a.0.cmp(&b.0));
                v
            };
            assert_eq!(key(&after), key(&before), "{}", d.name);
            // an op amp is still drawn as one: inputs left, output right
            if sch_core::glyphs::body_glyph(&before.symbol()).is_some() {
                assert!(after.pins.iter().all(|p| p.side == Some(match p.name.trim_start_matches(|c: char| c.is_ascii_digit()) { n if n.starts_with("OUT") => PinSide::Right, n if n.starts_with("IN") => PinSide::Left, _ => p.side.unwrap() })), "{}: {:?}", d.name, after.pins);
            }
        }
        assert!(done > 100 && kept > 5, "{done} arranged, {kept} kept");
    }

    /// On the canvas as a mouse does it: a pin dragged from the left to the right side, Ctrl+Z, the wheel about the pointer, and a
    /// drag on an empty place, which moves the view and no pin.
    #[test]
    fn the_canvas_drags_pins_undoes_zooms_and_moves() {
        let ctx = egui::Context::default();
        let mut f = PartForm { pins_text: "1 IN left\n2 GND left\n3 OUT right\n4 VCC right".into(), name: "X".into(), ..PartForm::default() };
        f.sym_draw.view = Some((20.0, [0.0, 0.0]));
        let frame = |f: &mut PartForm, events: Vec<egui::Event>| {
            let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(700.0, 600.0))), events, ..Default::default() };
            let mut out = ctx.run_ui(input, |ui| f.symbol_layout_ui(ui));
            out.textures_delta.clear();
        };
        let none = egui::Modifiers::NONE;
        let button = |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: none };
        let drag = |f: &mut PartForm, a: Pos2, b: Pos2| {
            frame(f, vec![egui::Event::PointerMoved(a)]);
            frame(f, vec![button(a, true)]);
            for t in [0.3, 0.7, 1.0] {
                frame(f, vec![egui::Event::PointerMoved(a + (b - a) * t)]);
            }
            frame(f, vec![button(b, false)]);
            frame(f, vec![]);
        };
        frame(&mut f, vec![]);
        let lay = f.to_def().unwrap().symbol().layout();
        let mid = f.sym_draw.canvas.center();
        let at = |p: (i32, i32)| mid + Vec2::new(p.0 as f32, p.1 as f32) * 20.0;
        let start = f.pins_text.clone();
        let tip = |n: &str| lay.pins.iter().find(|p| p.number == n).unwrap().tip;
        // pin 1 below pin 4 on the right
        let below = tip("4");
        drag(&mut f, at(tip("1")), at((below.0, below.1 + 1)));
        let sides = |f: &PartForm| rows_of(&f.pins_text).iter().map(|r| (r.number.clone(), r.side.clone())).collect::<Vec<_>>();
        assert_eq!(sides(&f).last(), Some(&("1".to_string(), "right".to_string())), "{}", f.pins_text);
        frame(&mut f, vec![egui::Event::Key { key: egui::Key::Z, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::COMMAND }]);
        assert_eq!(f.pins_text, start);
        // an empty place: the view moves with the pointer
        let empty = f.sym_draw.canvas.left_top() + Vec2::new(30.0, 30.0);
        drag(&mut f, empty, empty + Vec2::new(40.0, 20.0));
        let (scale, m) = f.sym_draw.view.unwrap();
        assert!(f.pins_text == start && scale == 20.0 && m[0] < -0.5 && m[1] < -0.2, "{m:?}");
        // the wheel: larger, the point under the pointer stays there
        let q = mid + Vec2::new(100.0, 50.0);
        let under = |v: (f32, [f32; 2])| (v.1[0] + 100.0 / v.0, v.1[1] + 50.0 / v.0);
        frame(&mut f, vec![egui::Event::PointerMoved(q)]);
        let before = f.sym_draw.view.unwrap();
        frame(&mut f, vec![egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: Vec2::new(0.0, 60.0), phase: egui::TouchPhase::Move, modifiers: none }]);
        for _ in 0..10 {
            frame(&mut f, vec![]);
        }
        let after = f.sym_draw.view.unwrap();
        let (a, b) = (under(before), under(after));
        assert!(after.0 > before.0 && (a.0 - b.0).abs() < 0.01 && (a.1 - b.1).abs() < 0.01, "{before:?} {after:?}");
    }
}
