//! "記号を絵で描く": the part's own drawing of its symbol (`sch_core::symbol_art::SymArt`) on the picture of the "③ ピン" tab.
//! The tools over the picture pick what a drag does: move the pins (`symedit.rs`), pick and move pieces of the drawing, or draw a
//! line, a rectangle, a circle, an arc or words. The points snap to a grid of the schematic's steps; the picked piece's numbers are
//! in the boxes below. A picked piece's corners are edited the way a pour's are on the board: drag a corner (or an arc's middle),
//! double click a side to put a corner there, Delete takes the picked corner away, the right click makes a side an arc or straight
//! (a rectangle becomes a closed shape of corners when it needs to). The pins stay on the box's sides (where the wires meet them); the box and the pin names can be left out.

use super::*;
use sch_core::symbol_art::{ArtShape, ArtVert, Grip, SymArt};

/// What a drag on the symbol's picture does.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DrawTool {
    /// Move the pins to another side or place (`symedit.rs`).
    #[default]
    Pins,
    Select,
    Line,
    Rect,
    Circle,
    Arc,
    /// Click the corners one by one; a double click (or a click on the first corner, or Enter) closes the shape.
    Poly,
    Text,
}

/// The tools as they are offered: the tool, its picture, its label and what it does.
const TOOLS: &[(DrawTool, Option<crate::icons::Icon>, &str, &str)] = &[
    (DrawTool::Pins, Some(crate::icons::Icon::PadTh), "ピン", "ピンをドラッグして、別の辺や順番に動かします。右クリックで前に空きを入れます"),
    (DrawTool::Select, Some(crate::icons::Icon::Select), "選ぶ", "絵の線や文字をクリックで選び、ドラッグで動かします。Shift を押しながらで足して選びます。Delete で消し、矢印キーで 1 目盛り動かします"),
    (DrawTool::Line, Some(crate::icons::Icon::Silk), "線", "ドラッグで線を引きます。前の線の終わりから引くと、折れ線としてつながります"),
    (DrawTool::Rect, Some(crate::icons::Icon::OutlineRect), "四角", "ドラッグで、角から角へ四角を描きます"),
    (DrawTool::Circle, Some(crate::icons::Icon::Hole), "円", "ドラッグで、中心から外へ円を描きます"),
    (DrawTool::Arc, Some(crate::icons::Icon::Rotate), "円弧", "ドラッグで、中心から外へ半円を描きます (指した向きから左回りに 180°)。角度は下の欄で直せます"),
    (DrawTool::Poly, Some(crate::icons::Icon::OutlinePoly), "多角形", "クリックで角を 1 つずつ置きます。ダブルクリック (または最初の角をクリック・Enter) で閉じます。Esc でやめます"),
    (DrawTool::Text, Some(crate::icons::Icon::Text), "文字", "クリックした所に文字を置きます。中身は下の欄で書きます"),
];

/// The grids a point snaps to, in schematic grid steps (the pins sit on whole steps).
const SNAPS: &[f32] = &[1.0, 0.5, 0.25, 0.1];

/// The drawing editor's state (the drawing itself is `PartForm::sym_art`).
#[derive(Clone, Debug, PartialEq)]
pub struct SymDraw {
    pub tool: DrawTool,
    /// The picked pieces (indices into the drawing's shapes).
    pub sel: Vec<usize>,
    pub snap: f32,
    /// Earlier drawings, the last one on top.
    undo: Vec<SymArt>,
    /// While dragging: where the drag started (grid units, snapped) and the last point it reached.
    drag: Option<([f32; 2], [f32; 2])>,
    /// The picture's middle and extent kept still while dragging.
    frozen: Option<(f32, f32, f32, f32)>,
    /// The line drawn last: a new line from its end goes on from it.
    last_line: Option<usize>,
    /// The corner (or arc middle) of the one picked piece that is picked, and whether it is being dragged.
    pub grip: Option<Grip>,
    gdrag: bool,
    /// The corners of a shape being drawn (`DrawTool::Poly`).
    pub poly: Vec<[f32; 2]>,
    /// Where the right click landed (grid units), for the menu of a side or a corner.
    menu_at: Option<[f32; 2]>,
    /// The canvas as the wheel and the drags left it: pixels per grid step and the point at its middle. None: the whole symbol, fitted.
    pub view: Option<(f32, [f32; 2])>,
    /// Where the canvas was drawn last (the screen).
    pub canvas: Rect,
    /// The pin text before each change made on the picture, the last one on top.
    pub pin_undo: Vec<String>,
}

impl Default for SymDraw {
    fn default() -> Self {
        Self { tool: DrawTool::Pins, sel: vec![], snap: 0.5, undo: vec![], drag: None, frozen: None, last_line: None, grip: None, gdrag: false, poly: vec![], menu_at: None, view: None, canvas: Rect::NOTHING, pin_undo: vec![] }
    }
}

/// `v` on the grid of `step`.
fn snap(v: f32, step: f32) -> f32 {
    if step <= 0.0 {
        return v;
    }
    ((v / step).round() * step * 1000.0).round() / 1000.0
}

impl SymDraw {
    fn checkpoint(&mut self, art: &SymArt) {
        if self.undo.last() != Some(art) {
            self.undo.push(art.clone());
        }
    }

    fn can_undo(&self, art: &SymArt) -> bool {
        self.undo.iter().any(|u| u != art)
    }

    fn undo(&mut self, art: &mut SymArt) {
        while let Some(a) = self.undo.pop() {
            if a != *art {
                *art = a;
                break;
            }
        }
        self.sel.retain(|&i| i < art.shapes.len());
        self.last_line = None;
        self.grip = None;
    }

    /// The one picked piece (its corners can be edited).
    pub fn one(&self) -> Option<usize> {
        match self.sel[..] {
            [i] => Some(i),
            _ => None,
        }
    }

    /// The grip of the one picked piece within `reach` of `p`.
    pub fn grip_at(&self, art: &SymArt, p: [f32; 2], reach: f32) -> Option<Grip> {
        let s = art.shapes.get(self.one()?)?;
        s.grips().into_iter().map(|(g, q)| (g, (q[0] - p[0]).hypot(q[1] - p[1]))).filter(|(_, d)| *d <= reach).min_by(|a, b| a.1.total_cmp(&b.1)).map(|(g, _)| g)
    }

    /// Puts a corner on the side of the one picked piece nearest `p`, and picks it.
    pub fn insert_corner(&mut self, art: &mut SymArt, p: [f32; 2]) -> bool {
        let Some(i) = self.one() else { return false };
        let mut s = art.shapes[i].clone();
        let Some(k) = s.insert_corner(p) else { return false };
        self.checkpoint(art);
        art.shapes[i] = s;
        self.grip = Some(Grip { k, mid: false });
        true
    }

    /// Closes the shape being drawn (three corners or more) into the drawing, and picks it.
    pub fn close_poly(&mut self, art: &mut SymArt) {
        let pts = std::mem::take(&mut self.poly);
        if pts.len() < 3 {
            return;
        }
        self.checkpoint(art);
        art.shapes.push(ArtShape::Poly { verts: pts.into_iter().map(|p| ArtVert { p, mid: None }).collect() });
        self.sel = vec![art.shapes.len() - 1];
        self.grip = None;
    }

    /// The piece nearest `p` within `reach` grid units (the one drawn last first when they tie).
    pub fn shape_at(art: &SymArt, p: [f32; 2], reach: f32) -> Option<usize> {
        art.shapes
            .iter()
            .enumerate()
            .rev()
            .map(|(i, s)| (i, s.distance(p)))
            .filter(|(_, d)| *d <= reach)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(i, _)| i)
    }

    /// The piece a drag of the drawing tools from `a` to `b` makes (None when it is too small to see).
    pub fn new_shape(tool: DrawTool, a: [f32; 2], b: [f32; 2]) -> Option<ArtShape> {
        let r = (b[0] - a[0]).hypot(b[1] - a[1]);
        match tool {
            DrawTool::Line if r > 0.0 => Some(ArtShape::Line { pts: vec![a, b] }),
            DrawTool::Rect if a[0] != b[0] && a[1] != b[1] => Some(ArtShape::Rect { a, b }),
            DrawTool::Circle if r > 0.0 => Some(ArtShape::Circle { c: a, r }),
            DrawTool::Arc if r > 0.0 => {
                // the angle of the point dragged to, as on paper (up is +)
                let from = (-(b[1] - a[1])).atan2(b[0] - a[0]).to_degrees();
                let from = (from.rem_euclid(360.0) * 10.0).round() / 10.0;
                Some(ArtShape::Arc { c: a, r, from, to: (from + 180.0).rem_euclid(360.0) })
            }
            _ => None,
        }
    }

    /// Ends a drag of a drawing tool from `a` to `b`: the new piece goes into the drawing (a line from the end of the line drawn
    /// last goes on from it) and is picked.
    pub fn finish(&mut self, art: &mut SymArt, a: [f32; 2], b: [f32; 2]) {
        let Some(shape) = Self::new_shape(self.tool, a, b) else { return };
        self.checkpoint(art);
        if self.tool == DrawTool::Line
            && let Some(i) = self.last_line
            && let Some(ArtShape::Line { pts }) = art.shapes.get_mut(i)
            && pts.last() == Some(&a)
        {
            pts.push(b);
            self.sel = vec![i];
            return;
        }
        art.shapes.push(shape);
        let i = art.shapes.len() - 1;
        self.sel = vec![i];
        self.last_line = (self.tool == DrawTool::Line).then_some(i);
    }

    /// Takes the picked pieces away; with a corner of the one picked piece picked, only that corner (when the piece stays a line or
    /// a shape).
    pub fn remove(&mut self, art: &mut SymArt) {
        if let (Some(i), Some(g)) = (self.one(), self.grip.filter(|g| !g.mid))
            && art.shapes[i].clone().remove_corner(g.k)
        {
            self.checkpoint(art);
            art.shapes[i].remove_corner(g.k);
            self.grip = None;
            return;
        }
        self.grip = None;
        if self.sel.is_empty() {
            return;
        }
        self.checkpoint(art);
        let mut sel = std::mem::take(&mut self.sel);
        sel.sort_unstable();
        sel.dedup();
        let n = art.shapes.len();
        for i in sel.into_iter().rev().filter(|&i| i < n) {
            art.shapes.remove(i);
        }
        self.last_line = None;
    }

    /// Moves the picked pieces by (dx, dy) grid units.
    pub fn shift(&mut self, art: &mut SymArt, dx: f32, dy: f32) {
        for &i in &self.sel {
            if let Some(s) = art.shapes.get_mut(i) {
                s.shift(dx, dy);
            }
        }
    }
}

impl PartForm {
    /// The bar of tools over the symbol's canvas, as over the schematic; then the grid, the whole view and undo.
    pub(super) fn sym_draw_tools(&mut self, ui: &mut egui::Ui) {
        let d = &mut self.sym_draw;
        let items: Vec<_> = TOOLS.iter().map(|t| (t.1, i18n::tr_ctx("記号", t.2), None)).collect();
        for (t, r) in TOOLS.iter().zip(crate::widgets::segment_row_icons(ui, &items, TOOLS.iter().position(|t| t.0 == d.tool))) {
            if r.on_hover_text(i18n::tr(t.3)).clicked() {
                d.tool = t.0;
                d.drag = None;
                d.last_line = None;
                d.poly.clear();
            }
        }
        let pins = d.tool == DrawTool::Pins;
        let rows = super::pintable::rows_of(&self.pins_text);
        let custom = rows.iter().any(|r| !r.side.is_empty() || r.gap > 0);
        let mut arrange = false;
        ui.horizontal(|ui| {
            // Ctrl+Z for the pins, while no box is being typed in (the drawing tools have theirs)
            let nothing = if pins { d.pin_undo.is_empty() } else { !d.can_undo(&self.sym_art) };
            let key = pins && ui.rect_contains_pointer(ui.clip_rect()) && !ui.ctx().egui_wants_keyboard_input() && ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::Z));
            if crate::widgets::unless(ui, nothing.then_some("戻す操作がありません"), egui::Button::new(i18n::tr("元に戻す"))).on_hover_text(i18n::tr("絵の上でした操作を、ひとつ前に戻します (Ctrl+Z)")).clicked() || key {
                if !pins {
                    d.undo(&mut self.sym_art);
                } else if let Some(t) = d.pin_undo.pop() {
                    self.pins_text = t;
                }
            }
            if crate::widgets::unless(ui, d.view.is_none().then_some("いまは全体が見えています"), egui::Button::new(i18n::tr("全体"))).on_hover_text(i18n::tr("記号の全体が見える大きさに戻します")).clicked() {
                d.view = None;
            }
            let why = if rows.is_empty() {
                Some("ピン表が空です")
            } else if !self.sym_art.shapes.is_empty() {
                Some("自分で描いた絵のある記号です。ピンを動かすと、絵と合わなくなります")
            } else {
                None
            };
            if crate::widgets::unless(ui, why, egui::Button::new(i18n::tr("役割で並べる"))).on_hover_text(i18n::tr("ピンの種類と名前から、読みやすい配置の案を作ります: 電源は上、GND は下、入力と制御は左、出力は右。同じ役割のピン (PA0〜PA7、SPI、アナログ入力など) はまとめて、間を空けます。気に入らない所は、ピンをドラッグして直せます。「元に戻す」で前の配置に戻ります")).clicked() {
                arrange = true;
            }
            if crate::widgets::unless(ui, (!custom).then_some("いまは自動の配置です"), egui::Button::new(i18n::tr("自動の配置に戻す"))).on_hover_text(i18n::tr("向きと空きを全部消して、前半のピンを左、後半を右に並べます")).clicked() {
                let mut rows = rows;
                for r in rows.iter_mut() {
                    r.side.clear();
                    r.gap = 0;
                }
                d.pin_undo.push(std::mem::replace(&mut self.pins_text, super::pintable::text_of(&rows)));
            }
            if !pins {
                ui.label(i18n::tr("目盛り"));
                egui::ComboBox::from_id_salt("sym_draw_snap").selected_text(format!("{}", d.snap)).width(56.0).show_ui(ui, |ui| {
                    for s in SNAPS {
                        ui.selectable_value(&mut d.snap, *s, format!("{s}"));
                    }
                }).response.on_hover_text(i18n::tr("絵の点が付く目盛りです。1 が回路図の 1 目盛り (ピンの間は 2 目盛り) です"));
            }
        });
        if arrange {
            let before = self.pins_text.clone();
            let done = self.arrange_by_role();
            if done.is_ok() {
                self.sym_draw.pin_undo.push(before);
                self.sym_draw.view = None;
            }
            self.pin_csv_msg = Some(done);
        }
    }

    /// Picks, moves and draws on the picture `rect` (only for the drawing tools). `to` / `from` turn grid units into the screen and
    /// back; `scale` is pixels per grid step.
    pub(super) fn sym_draw_canvas(&mut self, ui: &mut egui::Ui, rect: Rect, to: &dyn Fn((f32, f32)) -> Pos2, from: &dyn Fn(Pos2) -> (f32, f32), scale: f32) {
        let painter = ui.painter_at(rect);
        let accent = crate::canvas_theme::col(crate::canvas_theme::Role::Selection);
        // the picked pieces over the drawing
        for &i in &self.sym_draw.sel {
            if let Some(s) = self.sym_art.shapes.get(i) {
                let one = SymArt { shapes: vec![s.clone()], ..Default::default() };
                draw_lines(&painter, &one, to, scale, Stroke::new(3.0, accent));
                if let ArtShape::Text { .. } = s {
                    let (x0, x1, y0, y1) = s.bounds();
                    painter.rect_stroke(Rect::from_two_pos(to((x0, y0)), to((x1, y1))).expand(2.0), 2.0, Stroke::new(1.5, accent), egui::StrokeKind::Outside);
                }
            }
        }
        if self.sym_draw.tool == DrawTool::Pins {
            return;
        }
        let resp = ui.interact(rect, ui.id().with("sym_draw"), Sense::click_and_drag());
        let d = &mut self.sym_draw;
        let art = &mut self.sym_art;
        let step = d.snap;
        let snap_pt = |q: Pos2| {
            let g = from(q);
            [snap(g.0, step), snap(g.1, step)]
        };
        let press = ui.input(|i| i.pointer.press_origin());
        let shift_down = ui.input(|i| i.modifiers.shift);
        match d.tool {
            DrawTool::Select => {
                let reach = 8.0 / scale;
                let pressed = press.or(resp.interact_pointer_pos()).map(|q| {
                    let g = from(q);
                    [g.0, g.1]
                });
                let grip = pressed.and_then(|p| d.grip_at(art, p, reach));
                if resp.double_clicked() {
                    // a corner on the side of the picked piece
                    if let (None, Some(p)) = (grip, pressed)
                        && d.one().is_some_and(|i| art.shapes[i].distance(p) <= reach)
                    {
                        d.insert_corner(art, [snap(p[0], step), snap(p[1], step)]);
                    }
                } else if let Some(g) = grip.filter(|_| resp.clicked() || resp.drag_started_by(egui::PointerButton::Primary)) {
                    d.grip = Some(g);
                    if resp.drag_started_by(egui::PointerButton::Primary) {
                        d.checkpoint(art);
                        d.gdrag = true;
                    }
                } else if resp.clicked() || resp.drag_started_by(egui::PointerButton::Primary) {
                    d.grip = None;
                    let q = press.or(resp.interact_pointer_pos()).unwrap_or(rect.center());
                    let g = from(q);
                    let hit = SymDraw::shape_at(art, [g.0, g.1], 8.0 / scale);
                    match hit {
                        Some(i) if shift_down => {
                            if let Some(k) = d.sel.iter().position(|&s| s == i) {
                                if resp.clicked() {
                                    d.sel.remove(k);
                                }
                            } else {
                                d.sel.push(i);
                            }
                        }
                        Some(i) if !d.sel.contains(&i) => d.sel = vec![i],
                        Some(_) => {}
                        None if !shift_down => d.sel.clear(),
                        None => {}
                    }
                    if resp.drag_started_by(egui::PointerButton::Primary) && hit.is_some() {
                        d.checkpoint(art);
                        let s = [snap(g.0, d.snap), snap(g.1, d.snap)];
                        d.drag = Some((s, s));
                    }
                }
                if let (true, Some(g), Some(i), Some(q)) = (d.gdrag, d.grip, d.one(), resp.interact_pointer_pos().filter(|_| resp.dragged_by(egui::PointerButton::Primary))) {
                    art.shapes[i].set_grip(g, snap_pt(q));
                } else if let (Some((_, last)), Some(q)) = (d.drag, resp.interact_pointer_pos().filter(|_| resp.dragged_by(egui::PointerButton::Primary))) {
                    let now = snap_pt(q);
                    let (dx, dy) = (now[0] - last[0], now[1] - last[1]);
                    if dx != 0.0 || dy != 0.0 {
                        d.shift(art, dx, dy);
                        d.drag = d.drag.map(|(a, _)| (a, now));
                    }
                }
            }
            DrawTool::Poly => {
                if let Some(q) = resp.interact_pointer_pos() {
                    let p = snap_pt(q);
                    if resp.double_clicked() {
                        // (the first click of the two put a corner already)
                        d.close_poly(art);
                    } else if resp.clicked() {
                        let first = d.poly.first().copied();
                        if d.poly.len() >= 3 && first.is_some_and(|f| (f[0] - p[0]).hypot(f[1] - p[1]) * scale <= 6.0) {
                            d.close_poly(art);
                        } else if d.poly.last() != Some(&p) {
                            d.poly.push(p);
                        }
                    }
                }
                if !d.poly.is_empty() {
                    let mut pts: Vec<Pos2> = d.poly.iter().map(|p| to((p[0], p[1]))).collect();
                    if let Some(h) = resp.hover_pos() {
                        let p = snap_pt(h);
                        pts.push(to((p[0], p[1])));
                    }
                    painter.add(egui::Shape::line(pts, Stroke::new(2.0, accent)));
                    painter.circle_stroke(to((d.poly[0][0], d.poly[0][1])), 5.0, Stroke::new(1.5, accent));
                }
            }
            DrawTool::Text => {
                if resp.clicked()
                    && let Some(q) = resp.interact_pointer_pos()
                {
                    d.checkpoint(art);
                    art.shapes.push(ArtShape::Text { at: snap_pt(q), text: i18n::tr("文字").to_string(), size: 0.0 });
                    d.sel = vec![art.shapes.len() - 1];
                }
            }
            tool => {
                if resp.drag_started_by(egui::PointerButton::Primary) {
                    let a = snap_pt(press.unwrap_or(rect.center()));
                    d.drag = Some((a, a));
                }
                if let (Some((a, _)), Some(q)) = (d.drag, resp.interact_pointer_pos().filter(|_| resp.dragged_by(egui::PointerButton::Primary))) {
                    let b = snap_pt(q);
                    d.drag = Some((a, b));
                    if let Some(s) = SymDraw::new_shape(tool, a, b) {
                        draw_lines(&painter, &SymArt { shapes: vec![s], ..Default::default() }, to, scale, Stroke::new(2.0, accent));
                    }
                    painter.circle_filled(to((b[0], b[1])), 3.0, accent);
                }
                if resp.drag_stopped()
                    && let Some((a, b)) = d.drag
                {
                    d.finish(art, a, b);
                }
            }
        }
        if resp.drag_stopped() {
            d.drag = None;
            d.gdrag = false;
        }
        // the corners (squares) and arc middles (circles) of the one picked piece
        if let Some(i) = d.one()
            && let Some(sh) = art.shapes.get(i)
        {
            for (g, p) in sh.grips() {
                let at = to((p[0], p[1]));
                let fill = if d.grip == Some(g) { accent } else { Color32::WHITE };
                if g.mid {
                    painter.circle(at, 4.0, fill, Stroke::new(1.5, accent));
                } else {
                    painter.rect(Rect::from_center_size(at, Vec2::splat(8.0)), 0.0, fill, Stroke::new(1.5, accent), egui::StrokeKind::Middle);
                }
            }
        }
        // the right click on the picked piece: a side as an arc or straight, a corner here, the corner away
        if resp.secondary_clicked() {
            d.menu_at = resp.interact_pointer_pos().map(|q| {
                let g = from(q);
                [g.0, g.1]
            });
        }
        let target = d.menu_at.and_then(|p| {
            let i = d.one()?;
            let sh = art.shapes.get(i)?;
            if let Some(g) = d.grip_at(art, p, 8.0 / scale).filter(|g| !g.mid && matches!(sh, ArtShape::Line { .. } | ArtShape::Poly { .. })) {
                return Some(Err(g.k));
            }
            let (k, _, dist) = sh.nearest_side(p)?;
            let arc = match sh {
                ArtShape::Poly { verts } => Some(verts[k].mid.is_some()),
                ArtShape::Rect { .. } => Some(false),
                _ => None,
            };
            (dist <= 8.0 / scale).then_some(Ok((k, arc, p)))
        });
        resp.context_menu(|ui| match target {
            Some(Err(k)) => {
                if ui.button(i18n::tr("この角を消す")).on_hover_text(i18n::tr("角を消して、両どなりを 1 本の直線にします (線は 2 点、図形は 3 つの角より少なくはできません)")).clicked() {
                    d.grip = Some(Grip { k, mid: false });
                    d.remove(art);
                    ui.close();
                }
            }
            Some(Ok((k, arc, p))) => {
                if let Some(arc) = arc
                    && ui.button(i18n::tr(if arc { "この辺を直線にする" } else { "この辺を円弧にする" })).on_hover_text(i18n::tr("辺を直線と円弧で入れ替えます。円弧は、真ん中の丸い印をドラッグしてふくらみを変えます (四角は角の図形になります)")).clicked()
                {
                    d.checkpoint(art);
                    if let Some(i) = d.one() {
                        art.shapes[i].set_side_arc(k, !arc);
                    }
                    d.grip = None;
                    ui.close();
                }
                if ui.button(i18n::tr("ここに角を足す")).on_hover_text(i18n::tr("辺のこの場所に角を足します (ダブルクリックでも足せます)")).clicked() {
                    d.insert_corner(art, [snap(p[0], step), snap(p[1], step)]);
                    ui.close();
                }
            }
            None => {
                ui.label(i18n::tr("線や図形を 1 つ選んでから、辺や角を右クリックします"));
            }
        });
        // the point under the pointer, on the grid
        if let Some(q) = resp.hover_pos() {
            let p = snap_pt(q);
            painter.circle_stroke(to((p[0], p[1])), 3.0, Stroke::new(1.0, Color32::from_gray(120)));
            painter.text(rect.left_bottom() + Vec2::new(6.0, -4.0), Align2::LEFT_BOTTOM, format!("X {}  Y {}", p[0], p[1]), FontId::proportional(10.0), Color32::from_gray(110));
        }
        // keys: Delete takes the picked pieces away, the arrows move them, Ctrl+Z goes back, Esc ends the drawing tool
        if resp.hovered() {
            let (mut dx, mut dy) = (0.0, 0.0);
            let (del, undo, esc) = ui.input_mut(|i| {
                for (k, v) in [(egui::Key::ArrowLeft, (-1.0, 0.0)), (egui::Key::ArrowRight, (1.0, 0.0)), (egui::Key::ArrowUp, (0.0, -1.0)), (egui::Key::ArrowDown, (0.0, 1.0))] {
                    if i.consume_key(egui::Modifiers::NONE, k) {
                        (dx, dy) = v;
                    }
                }
                (
                    i.consume_key(egui::Modifiers::NONE, egui::Key::Delete) || i.consume_key(egui::Modifiers::NONE, egui::Key::Backspace),
                    i.consume_key(egui::Modifiers::COMMAND, egui::Key::Z),
                    i.consume_key(egui::Modifiers::NONE, egui::Key::Escape),
                )
            });
            let (enter, _) = ui.input_mut(|i| (i.consume_key(egui::Modifiers::NONE, egui::Key::Enter), ()));
            if enter && d.tool == DrawTool::Poly {
                d.close_poly(art);
            }
            let grip_at = d.grip.zip(d.one()).and_then(|(g, i)| art.shapes[i].grips().into_iter().find(|(h, _)| *h == g).map(|(_, p)| (g, i, p)));
            if let (true, Some((g, i, p))) = (dx != 0.0 || dy != 0.0, grip_at) {
                d.checkpoint(art);
                art.shapes[i].set_grip(g, [snap(p[0] + dx * step, step), snap(p[1] + dy * step, step)]);
            } else if (dx != 0.0 || dy != 0.0) && !d.sel.is_empty() {
                d.checkpoint(art);
                let step = d.snap;
                d.shift(art, dx * step, dy * step);
            }
            if del {
                d.remove(art);
            }
            if undo {
                d.undo(art);
            }
            if esc {
                if d.poly.is_empty() {
                    d.tool = DrawTool::Select;
                }
                d.poly.clear();
                d.drag = None;
            }
        }
    }

    /// The picture's middle and half extents to show (grid units): kept still while a piece is dragged.
    pub(super) fn sym_draw_view(&mut self, live: (f32, f32, f32, f32), dragging: bool) -> (f32, f32, f32, f32) {
        if dragging || self.sym_draw.drag.is_some() {
            *self.sym_draw.frozen.get_or_insert(live)
        } else {
            self.sym_draw.frozen = None;
            live
        }
    }

    /// The boxes under the picture: the drawing's switches, the picked piece's numbers and the buttons.
    pub(super) fn sym_draw_fields(&mut self, ui: &mut egui::Ui) {
        let before = self.sym_art.clone();
        let d = &mut self.sym_draw;
        let art = &mut self.sym_art;
        let touched = std::cell::Cell::new(false);
        let track = |r: egui::Response| {
            if r.drag_started() || r.gained_focus() || r.changed() && !r.dragged() && !r.has_focus() {
                touched.set(true);
            }
            r
        };
        ui.horizontal_wrapped(|ui| {
            let mut boxed = !art.no_box;
            if track(ui.checkbox(&mut boxed, i18n::tr("箱を描く"))).on_hover_text(i18n::tr("ピンが付く四角い箱を描きます。外すと、描いた絵が部品の形になります (ピンの線は箱の辺まで残ります)")).changed() {
                art.no_box = !boxed;
            }
            let mut names = !art.no_names;
            if track(ui.checkbox(&mut names, i18n::tr("ピンの名前を書く"))).on_hover_text(i18n::tr("箱の内側にピンの名前を書きます。絵と重なるときに外します (番号はいつも書きます)")).changed() {
                art.no_names = !names;
            }
            ui.label(i18n::tr("箱の大きさ"));
            track(ui.add(egui::DragValue::new(&mut art.min_hw).range(0..=30).prefix(i18n::tr("横 ")))).on_hover_text(i18n::tr("箱の横の半分 (回路図の目盛り)。0 はピンの数に合わせます。絵が入るように広げると、上下のピンも広がります"));
            track(ui.add(egui::DragValue::new(&mut art.min_hh).range(0..=30).prefix(i18n::tr("縦 ")))).on_hover_text(i18n::tr("箱の縦の半分 (回路図の目盛り)。0 はピンの数に合わせます"));
        });
        ui.horizontal_wrapped(|ui| {
            if crate::widgets::unless(ui, d.sel.is_empty().then_some("先に絵を選んでください"), egui::Button::new(i18n::tr("消す"))).on_hover_text(i18n::tr("選んだ線や文字を消します (Delete)")).clicked() {
                d.remove(art);
            }
            if crate::widgets::unless(ui, art.is_empty().then_some("絵はまだありません"), egui::Button::new(i18n::tr("絵を全部消す"))).on_hover_text(i18n::tr("描いた絵と、箱・ピンの名前の設定を全部消して、ふつうの記号に戻します (元に戻すで戻せます)")).clicked() {
                d.checkpoint(art);
                *art = SymArt::default();
                d.sel.clear();
                d.last_line = None;
            }
        });
        if let [i] = d.sel[..]
            && let Some(s) = art.shapes.get_mut(i)
        {
            let num = |ui: &mut egui::Ui, v: &mut f32, label: &str, tip: &str| {
                track(ui.add(egui::DragValue::new(v).speed(0.05).max_decimals(2).prefix(format!("{label} ")))).on_hover_text(i18n::tr(tip));
            };
            ui.horizontal_wrapped(|ui| match s {
                ArtShape::Line { pts } => {
                    ui.label(i18n::trf!("線 ({} 点)", pts.len()));
                    for (k, p) in pts.iter_mut().enumerate() {
                        ui.label(format!("{}:", k + 1));
                        num(ui, &mut p[0], "X", "点の横の位置 (回路図の目盛り、右が +)");
                        num(ui, &mut p[1], "Y", "点の縦の位置 (回路図の目盛り、下が +)");
                    }
                }
                ArtShape::Rect { a, b } => {
                    ui.label(i18n::tr("四角"));
                    num(ui, &mut a[0], "X1", "1 つ目の角の横の位置");
                    num(ui, &mut a[1], "Y1", "1 つ目の角の縦の位置 (下が +)");
                    num(ui, &mut b[0], "X2", "向かいの角の横の位置");
                    num(ui, &mut b[1], "Y2", "向かいの角の縦の位置 (下が +)");
                }
                ArtShape::Circle { c, r } => {
                    ui.label(i18n::tr("円"));
                    num(ui, &mut c[0], "X", "中心の横の位置");
                    num(ui, &mut c[1], "Y", "中心の縦の位置 (下が +)");
                    num(ui, r, "R", "半径 (回路図の目盛り)");
                    *r = r.max(0.05);
                }
                ArtShape::Arc { c, r, from, to } => {
                    ui.label(i18n::tr("円弧"));
                    num(ui, &mut c[0], "X", "中心の横の位置");
                    num(ui, &mut c[1], "Y", "中心の縦の位置 (下が +)");
                    num(ui, r, "R", "半径 (回路図の目盛り)");
                    *r = r.max(0.05);
                    track(ui.add(egui::DragValue::new(from).speed(1.0).range(-360.0..=360.0).suffix("°").prefix(i18n::tr("から ")))).on_hover_text(i18n::tr("始まりの角度。0° が右、90° が上で、左回りに「まで」の角度へ描きます"));
                    track(ui.add(egui::DragValue::new(to).speed(1.0).range(-360.0..=360.0).suffix("°").prefix(i18n::tr("まで ")))).on_hover_text(i18n::tr("終わりの角度。0° が右、90° が上"));
                }
                ArtShape::Poly { verts } => {
                    ui.label(i18n::trf!("図形 (角 {} 個)", verts.len()));
                    match d.grip.and_then(|g| verts.get_mut(g.k).map(|v| (g, v))) {
                        Some((g, v)) => {
                            let p = if g.mid { v.mid.get_or_insert(v.p) } else { &mut v.p };
                            ui.label(i18n::tr(if g.mid { "円弧の中ほど" } else { "角" }));
                            num(ui, &mut p[0], "X", "選んだ点の横の位置 (回路図の目盛り)");
                            num(ui, &mut p[1], "Y", "選んだ点の縦の位置 (下が +)");
                        }
                        None => {
                            ui.small(i18n::tr("角 (四角の印) をドラッグで動かす・辺をダブルクリックで角を足す・右クリックで辺を円弧に"));
                        }
                    }
                }
                ArtShape::Text { at, text, size } => {
                    ui.label(i18n::tr("文字"));
                    track(ui.add(egui::TextEdit::singleline(text).desired_width(120.0))).on_hover_text(i18n::tr("書く文字です。回転しても読める向きで書きます"));
                    num(ui, &mut at[0], "X", "文字の中心の横の位置");
                    num(ui, &mut at[1], "Y", "文字の中心の縦の位置 (下が +)");
                    if *size <= 0.0 {
                        *size = sch_core::symbol_art::TEXT_SIZE;
                    }
                    track(ui.add(egui::DragValue::new(size).speed(0.02).range(0.2..=5.0).max_decimals(2).prefix(i18n::tr("高さ ")))).on_hover_text(i18n::tr("文字の高さ (回路図の目盛り)。ピンの名前は 0.7 くらいです"));
                }
            });
        } else if d.tool != DrawTool::Pins {
            ui.small(i18n::tr("絵を 1 つ選ぶと、ここで位置と大きさを数字で直せます"));
        }
        if touched.get() {
            // the drawing before this change goes on the stack once, when the change starts
            if d.undo.last() != Some(&before) && before != *art {
                d.undo.push(before);
            }
        }
    }
}

/// The lines and circles of `art` on the picture.
pub(super) fn draw_lines(painter: &egui::Painter, art: &SymArt, to: &dyn Fn((f32, f32)) -> Pos2, scale: f32, stroke: Stroke) {
    for s in art.lines() {
        match s {
            sch_core::symbol_shapes::Sh::L(a, b, c, e) => {
                painter.line_segment([to((a, b)), to((c, e))], stroke);
            }
            sch_core::symbol_shapes::Sh::C(x, y, r) => {
                painter.circle_stroke(to((x, y)), r * scale, stroke);
            }
        }
    }
}

/// The words of `art` on the picture.
pub(super) fn draw_texts(painter: &egui::Painter, art: &SymArt, to: &dyn Fn((f32, f32)) -> Pos2, scale: f32, color: Color32) {
    for (text, at, size) in art.texts() {
        painter.text(to((at[0], at[1])), Align2::CENTER_CENTER, text, FontId::proportional((size * scale).clamp(6.0, 40.0)), color);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drags_make_shapes_and_lines_go_on() {
        let mut d = SymDraw { tool: DrawTool::Line, ..Default::default() };
        let mut art = SymArt::default();
        d.finish(&mut art, [0.0, 0.0], [2.0, 0.0]);
        // from the end of the last line: one line of three points
        d.finish(&mut art, [2.0, 0.0], [2.0, 2.0]);
        assert_eq!(art.shapes, vec![ArtShape::Line { pts: vec![[0.0, 0.0], [2.0, 0.0], [2.0, 2.0]] }]);
        // a drag of nothing makes nothing
        d.finish(&mut art, [1.0, 1.0], [1.0, 1.0]);
        assert_eq!(art.shapes.len(), 1);
        d.tool = DrawTool::Circle;
        d.finish(&mut art, [0.0, 0.0], [3.0, 4.0]);
        assert_eq!(art.shapes[1], ArtShape::Circle { c: [0.0, 0.0], r: 5.0 });
        d.tool = DrawTool::Arc;
        d.finish(&mut art, [0.0, 0.0], [0.0, -1.0]);
        // dragged straight up: from 90 to 270 (the left half)
        assert_eq!(art.shapes[2], ArtShape::Arc { c: [0.0, 0.0], r: 1.0, from: 90.0, to: 270.0 });
        assert_eq!(d.sel, vec![2]);
        // pick, move, take away, undo
        assert_eq!(SymDraw::shape_at(&art, [1.0, 0.1], 0.3), Some(0));
        d.sel = vec![0];
        d.shift(&mut art, 1.0, 0.0);
        assert_eq!(art.shapes[0], ArtShape::Line { pts: vec![[1.0, 0.0], [3.0, 0.0], [3.0, 2.0]] });
        d.remove(&mut art);
        assert_eq!(art.shapes.len(), 2);
        d.undo(&mut art);
        assert_eq!(art.shapes.len(), 3);
    }

    /// The corners of the one picked piece: put on a side, taken away (only the corner), a shape closed from clicked corners.
    #[test]
    fn corners_of_the_picked_piece() {
        let mut d = SymDraw { tool: DrawTool::Rect, ..Default::default() };
        let mut art = SymArt::default();
        d.finish(&mut art, [-2.0, -1.0], [2.0, 1.0]);
        assert_eq!(d.one(), Some(0));
        assert_eq!(d.grip_at(&art, [2.1, 1.0], 0.3), Some(Grip { k: 2, mid: false }));
        // a corner on the top side: the rectangle becomes a shape of five corners, the new one picked
        assert!(d.insert_corner(&mut art, [0.0, -1.0]));
        assert!(matches!(&art.shapes[0], ArtShape::Poly { verts } if verts.len() == 5));
        assert_eq!(d.grip, Some(Grip { k: 1, mid: false }));
        // Delete takes only that corner; with no corner picked, the piece
        d.remove(&mut art);
        assert!(matches!(&art.shapes[0], ArtShape::Poly { verts } if verts.len() == 4));
        d.remove(&mut art);
        assert!(art.shapes.is_empty());
        d.undo(&mut art);
        assert_eq!(art.shapes.len(), 1);
        // a shape from three clicked corners
        d.poly = vec![[0.0, 0.0], [2.0, 0.0], [0.0, 2.0]];
        d.close_poly(&mut art);
        assert!(d.poly.is_empty());
        assert_eq!(d.sel, vec![1]);
        assert!(matches!(&art.shapes[1], ArtShape::Poly { verts } if verts.len() == 3));
    }

    /// The drawing goes into the saved part and comes back when it is opened again; the part then draws it, not its glyph.
    #[test]
    fn the_drawing_is_saved_with_the_part() {
        let mut f = PartForm { name: "MYRELAY".into(), pins_text: "1 A left\n2 B right".into(), glyph: "diode".into(), ..Default::default() };
        f.sym_art = SymArt { shapes: vec![ArtShape::Rect { a: [-1.0, -1.0], b: [1.0, 1.0] }, ArtShape::Text { at: [0.0, 0.0], text: "K".into(), size: 0.0 }], no_names: true, ..Default::default() };
        let def = f.to_def().unwrap();
        assert_eq!(def.symbol_art.as_ref(), Some(&f.sym_art));
        let sym = def.symbol();
        assert!(sym.has_art());
        assert_eq!(sch_core::glyphs::body_glyph(&sym), None);
        let back = PartForm::from_def(&def);
        assert_eq!(back.sym_art, f.sym_art);
        // an empty drawing is not saved
        f.sym_art = SymArt::default();
        assert_eq!(f.to_def().unwrap().symbol_art, None);
    }
}
