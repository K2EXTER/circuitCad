//! What a click does for the active tool (parts, pads, polygons, ...).

use super::*;

impl BoardEditor {
    /// Move the selected part to the other side of the board.
    pub(super) fn flip_selected_part(&mut self) {
        if let Some(Item::Part(i)) = self.selected
            && i < self.board.parts.len() {
                if self.board.is_locked(&self.board.parts[i].refdes) {
                    self.status = "この部品は固定されています。固定を外すと付け替えられます (選択パネルのボタン)".into();
                    return;
                }
                self.checkpoint();
                let r = self.board.parts[i].refdes.clone();
                self.board.flip_part(&r);
                let side = if self.board.parts[i].side == Side::Bottom { "裏面" } else { "表面" };
                self.status = format!("{r} を{side}に移しました");
            }
    }

    pub(super) fn finish_polygon(&mut self) {
        let mut verts = std::mem::take(&mut self.poly_verts);
        self.poly.clear();
        self.arc_mid = None;
        // a double click puts the last corner twice
        while verts.len() > 1 && verts[verts.len() - 1].p.dist(verts[verts.len() - 2].p) < 1e-9 {
            verts.pop();
        }
        let shape = pcb_core::shape::Shape { verts };
        if shape.flatten().len() < 3 {
            self.status = "多角形には3点以上が必要です".into();
            return;
        }
        self.checkpoint();
        match self.tool {
            Tool::OutlinePoly => {
                self.board.outline = shape.flatten();
                self.fit_pending = false;
                self.status = "基板外形を設定しました".into();
            }
            Tool::Zone if self.zone_op == pcb_core::model::ShapeOp::Sub => {
                let before = self.copper_area_of_layer();
                // a shape that takes away: from the selected pour, or from every pour of the layer (of the net chosen) it reaches
                let selected = match self.selected {
                    Some(Item::Zone(i)) if self.board.zones.get(i).is_some_and(|z| z.side == self.side) => Some(i),
                    _ => None,
                };
                let n = if let Some(i) = selected {
                    self.board.zones[i].shapes.push(pcb_core::model::ZoneShape { shape, op: pcb_core::model::ShapeOp::Sub });
                    1
                } else {
                    let net = Some(self.hole_net.as_str()).filter(|n| !n.is_empty());
                    pcb_core::zonefill::add_zone_cut(&mut self.board, self.side, net, &shape)
                };
                let after = self.copper_area_of_layer();
                self.status = if n > 0 && after < before - 1e-6 {
                    format!("{n} 枚のベタから、この形を引きました (ベタを選ぶと、中の図形を消せます)")
                } else if n > 0 {
                    format!("{n} 枚のベタに、引く図形を足しましたが、銅は減りませんでした。その範囲に、このベタの銅がありません (ほかのネットの配線のまわりのすき間や、ベタの外かもしれません)")
                } else {
                    "引くベタがありません。ベタの上に描いてください (層は、いま作業している面です)".into()
                };
            }
            Tool::Zone => {
                // a shape that adds: another shape of the selected pour of the same net and layer, or a pour of its own
                let into = match self.selected {
                    Some(Item::Zone(i)) if self.board.zones.get(i).is_some_and(|z| z.side == self.side && z.net == self.zone_net) => Some(i),
                    _ => None,
                };
                let before = self.copper_area_of_layer();
                if let Some(i) = into {
                    self.board.zones[i].shapes.push(pcb_core::model::ZoneShape { shape, op: pcb_core::model::ShapeOp::Add });
                    self.status = format!("選んだベタに、図形を足しました (ネット {})", self.zone_net);
                } else {
                    let mut z = Zone::from_shape(&self.zone_net, self.side, shape);
                    z.clearance = self.zone_clearance;
                    z.thermal = self.zone_thermal;
                    self.board.zones.push(z);
                    self.selected = Some(Item::Zone(self.board.zones.len() - 1));
                    self.status = format!("ゾーンを追加しました (ネット {})。続けて描くと、このベタに図形を足せます", self.zone_net);
                }
                // a pour that touches nothing of its net is dropped as an island (「孤立した銅の破片を消す」): say so, or the shape seems lost
                if self.copper_area_of_layer() <= before + 1e-6 {
                    self.status = format!("図形を足しましたが、銅が増えません。このネット ({}) のパッド・ビア・配線のどれにも触れていないので、孤立した銅として消えています (うすい灰色の破線で見えます)。パッドやビア・配線にかかるように描いてください", self.zone_net);
                }
            }
            Tool::Keepout => self.add_keepout(shape.flatten()),
            _ => {}
        }
    }

    /// The direction the drawn outline leaves its last point in (for a tangent arc), if it has two points.
    fn poly_tangent(&self) -> Option<(f64, f64)> {
        let n = self.poly.len();
        (n >= 2).then(|| (self.poly[n - 1].x - self.poly[n - 2].x, self.poly[n - 1].y - self.poly[n - 2].y))
    }

    /// The points a click at `p` would add in the arc modes (the arc, or the straight line when there is no arc).
    fn arc_to(&self, p: Point) -> Vec<Point> {
        let Some(&last) = self.poly.last() else { return vec![p] };
        let arc = match self.poly_mode {
            PolyMode::ArcThrough => self.arc_mid.and_then(|m| pcb_core::outline::arc_through(last, m, p)),
            PolyMode::ArcTangent => self.poly_tangent().and_then(|t| pcb_core::outline::arc_tangent(last, t, p)),
            _ => None,
        };
        arc.unwrap_or_else(|| vec![p])
    }

    /// The copper area (mm²) of all the pours of the layer that is worked on, as it is drawn: to see whether a shape changed it.
    fn copper_area_of_layer(&self) -> f64 {
        let conn = pcb_core::drc::connectivity(&self.board);
        pcb_core::zonefill::merged_fills(&self.board, &conn)
            .iter()
            .filter(|(side, _, _)| *side == self.side)
            .flat_map(|(_, _, shapes)| shapes.iter())
            .map(|s| pcb_core::geom::signed_area(&s.outer).abs() - s.holes.iter().map(|h| pcb_core::geom::signed_area(h).abs()).sum::<f64>())
            .sum()
    }

    /// The points of the arc from the last point through `mid` to `end` (just `end` when they are on a line).
    fn arc_to_with(&self, mid: Point, end: Point) -> Vec<Point> {
        let Some(&last) = self.poly.last() else { return vec![end] };
        pcb_core::outline::arc_through(last, mid, end).unwrap_or_else(|| vec![end])
    }

    /// The outline of the circle or rectangle being drawn from `self.pending` to `p`.
    fn shape_to(&self, p: Point) -> Option<Vec<Point>> {
        let a = self.pending?;
        match self.poly_mode {
            PolyMode::Circle => {
                let r = a.dist(p);
                (r > 1e-6).then(|| pcb_core::outline::ellipse(a.x - r, a.y - r, a.x + r, a.y + r))
            }
            PolyMode::Rect => ((a.x - p.x).abs() > 1e-6 && (a.y - p.y).abs() > 1e-6).then(|| pcb_core::outline::rounded_rect(a.x, a.y, p.x, p.y, self.shape_round)),
            _ => None,
        }
    }

    /// What is drawn from the last point to the cursor `p` for the picture while the polygon is drawn: the line, the arc or the shape.
    pub(super) fn polygon_preview(&self, p: Point) -> Vec<Point> {
        match self.poly_mode {
            PolyMode::Lines => self.poly.last().map(|l| vec![*l, p]).unwrap_or_default(),
            PolyMode::ArcThrough if self.arc_mid.is_none() => self.poly.last().map(|l| vec![*l, p]).unwrap_or_default(),
            PolyMode::ArcThrough | PolyMode::ArcTangent => {
                let mut v: Vec<Point> = self.poly.last().copied().into_iter().collect();
                v.extend(self.arc_to(p));
                v
            }
            PolyMode::Circle | PolyMode::Rect => {
                let mut v = self.shape_to(p).unwrap_or_default();
                if let Some(first) = v.first().copied() {
                    v.push(first);
                }
                v
            }
        }
    }

    /// Change what the next click draws (the half-made arc or circle is dropped).
    pub(super) fn set_poly_mode(&mut self, mode: PolyMode) {
        if self.poly_mode != mode {
            self.arc_mid = None;
            self.pending = None;
        }
        self.poly_mode = mode;
        self.status = match mode {
            PolyMode::Lines => "直線: クリックで次の点",
            PolyMode::ArcThrough => "3点円弧: 途中の点、終点の順にクリック",
            PolyMode::ArcTangent => "接線円弧: 終点をクリック (直前の線になめらかにつながる)",
            PolyMode::Circle => "円: 中心、円周の点の順にクリック",
            PolyMode::Rect => "長方形: 反対側の角をクリック",
        }
        .into();
    }

    /// Take back the last corner of the shape being drawn (and the arc from it).
    pub(super) fn poly_back(&mut self) {
        self.arc_mid = None;
        self.pending = None;
        if self.poly_verts.pop().is_some() {
            // the polygon of short pieces is made again from the corners that are left
            self.poly = pcb_core::shape::Shape { verts: self.poly_verts.clone() }.flatten();
            if let Some(last) = self.poly_verts.last_mut() {
                last.arc_mid = None;
                self.poly = pcb_core::shape::Shape { verts: self.poly_verts.clone() }.flatten();
            }
        }
        if self.poly_verts.is_empty() {
            self.poly.clear();
        }
    }

    /// The menu of the right click while a shape is drawn.
    pub(super) fn polygon_menu(&mut self, ui: &mut egui::Ui) {
        ui.label(i18n::tr("次に描くもの"));
        for (m, text) in [(PolyMode::Lines, "直線 (S)"), (PolyMode::ArcThrough, "3点円弧 (A)"), (PolyMode::ArcTangent, "接線円弧 (T)")] {
            if ui.selectable_label(self.poly_mode == m, text).clicked() {
                self.set_poly_mode(m);
                ui.close();
            }
        }
        ui.separator();
        if crate::widgets::unless(ui, self.poly_verts.is_empty().then_some("まだ点を置いていません"), egui::Button::new(i18n::tr("最後の点を戻す (Backspace)"))).clicked() {
            self.poly_back();
            ui.close();
        }
        if crate::widgets::unless(ui, (!(self.poly.len() >= 3)).then_some("点を 3 つ以上置くと確定できます"), egui::Button::new(i18n::tr("確定 (閉じて、ベタ・外形にする)"))).clicked() {
            self.finish_polygon();
            ui.close();
        }
        if ui.button(i18n::tr("描きかけを取り消す (Esc)")).on_hover_text(i18n::tr("いま描いている図形を、置かずにやめます。すでに置いたものは消えません")).clicked() {
            self.poly.clear();
            self.poly_verts.clear();
            self.arc_mid = None;
            self.pending = None;
            self.status = "多角形の入力を取り消しました".into();
            ui.close();
        }
    }

    /// Add a corner of the shape being drawn (a straight line from the last one), and the same to the polygon of short pieces.
    fn poly_push(&mut self, p: Point) {
        self.poly.push(p);
        self.poly_verts.push(pcb_core::shape::Vertex::line(p));
    }

    /// Add the arc from the last corner to `end` (through `mid`): the points of the arc go to the polygon of short pieces, and the last
    /// corner keeps the point the arc passes through. `end` becomes a corner, unless it is the first one (the shape is closed).
    fn poly_arc(&mut self, mid: Point, end: Point, closing: bool) {
        let pts = self.arc_to_with(mid, end);
        if pts.len() <= 1 {
            // no arc (the points are on a line): a straight line
            if closing {
                return;
            }
            self.poly_push(end);
            return;
        }
        if let Some(last) = self.poly_verts.last_mut() {
            last.arc_mid = Some(mid);
        }
        self.poly.extend(pts);
        if !closing {
            self.poly_verts.push(pcb_core::shape::Vertex::line(end));
        }
    }

    /// A click while a polygon is drawn: it adds a corner, an arc, or finishes a circle or a rectangle. A click on the first point closes it.
    pub(super) fn polygon_click(&mut self, p: Point) {
        let near_first = self.poly.len() >= 3 && self.poly[0].dist(p) < 6.0 / self.zoom as f64;
        match self.poly_mode {
            PolyMode::Lines => {
                if near_first {
                    self.finish_polygon();
                } else if self.poly.last().is_none_or(|l| l.dist(p) > 1e-9) {
                    self.poly_push(p);
                }
            }
            PolyMode::ArcThrough => {
                if self.poly.is_empty() {
                    self.poly_push(p);
                } else if self.arc_mid.is_none() {
                    self.arc_mid = Some(p);
                    self.status = "円弧: 終点をクリック (途中の点を通る円弧になります)".into();
                } else {
                    let mid = self.arc_mid.take().unwrap_or(p);
                    let end = if near_first { self.poly[0] } else { p };
                    self.poly_arc(mid, end, near_first);
                    if near_first {
                        self.finish_polygon();
                    }
                }
            }
            PolyMode::ArcTangent => {
                if self.poly.is_empty() {
                    self.poly_push(p);
                } else {
                    let end = if near_first { self.poly[0] } else { p };
                    // the arc from the last corner in the direction of the last piece; its middle point is what the shape keeps
                    let pts = self.arc_to(end);
                    if pts.len() > 1 {
                        let mid = pts[(pts.len() - 1) / 2];
                        self.poly_arc(mid, end, near_first);
                    } else if !near_first {
                        self.poly_push(end);
                    }
                    if near_first {
                        self.finish_polygon();
                    }
                }
            }
            PolyMode::Circle | PolyMode::Rect => {
                if self.pending.is_none() {
                    self.pending = Some(p);
                    self.status = if self.poly_mode == PolyMode::Circle { "円: 円周の点をクリック (半径が決まります)".into() } else { "長方形: 反対側の角をクリック".into() };
                } else if let Some(a) = self.pending {
                    let shape = match self.poly_mode {
                        PolyMode::Circle if a.dist(p) > 1e-6 => Some(pcb_core::shape::Shape::circle(a, a.dist(p))),
                        PolyMode::Rect if (a.x - p.x).abs() > 1e-6 && (a.y - p.y).abs() > 1e-6 => Some(pcb_core::shape::Shape::rect(a.x, a.y, p.x, p.y, self.shape_round)),
                        _ => None,
                    };
                    if let Some(shape) = shape {
                        self.pending = None;
                        self.poly = shape.flatten();
                        self.poly_verts = shape.verts;
                        self.finish_polygon();
                    }
                }
            }
        }
    }

    pub(super) fn click(&mut self, p: Point) {
        match self.tool {
            Tool::Select if self.ctrl_down => {
                // Ctrl+click: the object under the pointer joins the selection or leaves it; on empty ground nothing changes
                if let Some(it) = self.hit_test(p).filter(|it| !matches!(it, Item::Zone(_))) {
                    self.toggle_in_selection(&[it]);
                }
            }
            Tool::Select => {
                self.multi.clear();
                // a corner of a shape of the selected pour: it is picked (to be dragged or taken away), the selection stays
                if let Some(h) = self.zone_handle_at(p) {
                    self.vsel = Some(h);
                    self.status = "頂点を選びました (ドラッグで動かせます。Delete で消します。右クリックでメニュー)".into();
                    return;
                }
                self.vsel = None;
                self.selected = self.hit_test(p);
                if let Some(Item::Label(i)) = self.selected
                    && let Some(r) = self.board.texts.get(i).map(|t| t.refdes.clone()) {
                        self.status = format!("{r} のシルク文字: ドラッグで動かせます。R で回転、Delete で元の位置に戻ります。大きさは選択パネルで変えます");
                    }
                if let Some(Item::Text(_)) = self.selected {
                    self.status = "シルクの文字: ドラッグで動かせます。R で回転、Delete で消します。内容・大きさは選択パネルで変えます".into();
                }
            }
            Tool::Track if self.trunk_mode => self.trunk_click(p),
            Tool::Track => match self.pending.take() {
                None => self.pending = Some(p),
                Some(a) => {
                    self.checkpoint();
                    self.push_route(a, p);
                    self.pending = Some(p); // continue the route
                }
            },
            Tool::Measure => self.measure_click(p),
            Tool::Text if self.text_kind > 0 => self.put_art(p),
            Tool::Text => {
                self.checkpoint();
                let height = self.text_height.max(self.board.rules.min_silk_text);
                match pcb_core::silkedit::add_text(&mut self.board, "TEXT", p, height, 0, self.side) {
                    Ok(i) => {
                        self.selected = Some(Item::Text(i));
                        self.multi.clear();
                        self.status = "文字を置きました。選択パネルで内容・大きさ・向きを変えられます (ドラッグで動かせます。R で回転、Delete で消します)".into();
                    }
                    Err(e) => {
                        self.undo.pop();
                        self.status = e;
                    }
                }
            }
            Tool::Silk => match self.pending.take() {
                None => self.pending = Some(p),
                Some(a) => {
                    self.checkpoint();
                    let width = self.silk_width.max(self.board.rules.min_silk_width);
                    self.board.silk.push(SilkLine { side: self.side.outer(), a, b: p, width, refdes: String::new() });
                    self.pending = Some(p);
                }
            },
            Tool::OutlineRect => match self.pending.take() {
                None => self.pending = Some(p),
                Some(a) => {
                    let (x0, x1) = (a.x.min(p.x), a.x.max(p.x));
                    let (y0, y1) = (a.y.min(p.y), a.y.max(p.y));
                    if x1 > x0 && y1 > y0 {
                        self.checkpoint();
                        self.set_outline_box(x0, y0, x1, y1);
                        self.size_w = x1 - x0;
                        self.size_h = y1 - y0;
                    }
                }
            },
            Tool::OutlinePoly | Tool::Zone | Tool::Keepout => self.polygon_click(p),
            Tool::PadTh => {
                self.checkpoint();
                self.board.pads.push(Pad::new(p, PadShape::Circle { d: self.pad_size }, Some(self.pad_drill), self.side.outer()));
            }
            Tool::PadSmd => {
                self.checkpoint();
                self.board.pads.push(Pad::new(p, self.smd_shape(), None, self.side.outer()));
            }
            Tool::Via => {
                self.checkpoint();
                // the via is for a net: the one chosen in the tool's settings, or else the net of what it is put on
                let net = self.via_net_at(p);
                self.status = if net.is_empty() { "ビアを置きました (ネットなし。配線でつなぐと、そのネットになります)".into() } else { format!("ビアを置きました (ネット {net})") };
                self.board.vias.push(Via { pos: p, diameter: self.via_dia, drill: self.via_drill, net });
            }
            Tool::Hole => {
                self.checkpoint();
                self.board.holes.push(Hole::new(p, self.hole_drill));
            }
        }
    }
}

impl BoardEditor {
    /// The pad the SMD pad tool puts down, from its settings.
    pub(super) fn smd_shape(&self) -> PadShape {
        if self.smd_oval {
            PadShape::Oval { w: self.smd_w, h: self.smd_h }
        } else {
            PadShape::Rect { w: self.smd_w, h: self.smd_h }
        }
    }
}

impl BoardEditor {
    /// The text tool with a code or a picture chosen: put it down at `p` (a picture asks for its file) and pick it.
    fn put_art(&mut self, p: Point) {
        use pcb_core::model::Art;
        let min = self.board.rules.min_silk_width;
        let (text, art, height) = match self.text_kind {
            1 => ("https://example.com".to_string(), Art::Qr, 15.0),
            2 => ("V1.0".to_string(), Art::Barcode, 8.0),
            _ => {
                let Some(path) = rfd::FileDialog::new().add_filter("PNG", &["png"]).pick_file() else { return };
                match read_picture(&path) {
                    Ok(art) => (path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(), art, 10.0),
                    Err(e) => {
                        self.status = e;
                        return;
                    }
                }
            }
        };
        self.checkpoint();
        let height = pcb_core::silkart::min_height(&text, &art, min).max(height);
        match pcb_core::silkedit::add_art(&mut self.board, &text, art, p, height, self.side) {
            Ok(i) => {
                self.selected = Some(Item::Text(i));
                self.multi.clear();
                self.status = i18n::tr("置きました。選択パネルで中身・大きさ・向きを変えられます (ドラッグで動かせます。R で回転、Delete で消します)").into();
            }
            Err(e) => {
                self.undo.pop();
                self.status = e;
            }
        }
    }
}

/// A PNG as what the silk prints of it: dark parts are printed, light and see-through ones are not.
pub(super) fn read_picture(path: &std::path::Path) -> Result<pcb_core::model::Art, String> {
    let img = image::open(path).map_err(|e| i18n::trf!("画像を読めませんでした: {e}。PNG の画像を選んでください"))?.to_luma_alpha8();
    let luma: Vec<u8> = img.pixels().map(|p| 255 - ((255 - p.0[0] as u32) * p.0[1] as u32 / 255) as u8).collect();
    pcb_core::silkart::picture(img.width() as usize, img.height() as usize, &luma)
}
