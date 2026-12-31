//! Seeing one net at a glance: the net under the pointer glows (Select tool). The big pours also
//! carry their net name, so two pours of one colour are told apart by their names.

use super::*;
use pcb_core::geom::inside_polygon;
use pcb_core::zonefill::FillShape;

const HOVER: Color32 = Color32::from_rgb(120, 225, 255);

fn inside_shape(s: &FillShape, p: Point) -> bool {
    inside_polygon(&s.outer, p) && !s.holes.iter().any(|h| inside_polygon(h, p))
}

impl BoardEditor {
    /// The net of the copper at `p` on a layer that is shown: a pad, a via, a track, then a pour (its copper, not its outline).
    pub(super) fn net_under(&self, p: Point) -> Option<String> {
        let tol = 3.0 / self.zoom as f64;
        let conn = self.cached_connectivity();
        if let Some(j) = self.pad_under(p) {
            return conn.pad_net(j).map(str::to_string).filter(|n| !n.is_empty());
        }
        for (k, v) in self.board.vias.iter().enumerate() {
            if self.vis.vias && p.dist(v.pos) <= v.diameter / 2.0 + tol {
                return conn.via_net(k).map(str::to_string);
            }
        }
        for (i, t) in self.board.tracks.iter().enumerate().filter(|(_, t)| self.vis.tracks && self.side_visible(t.side)) {
            if seg_dist(p, t.a, t.b) <= t.width / 2.0 + tol {
                return conn.track_net(i).map(str::to_string);
            }
        }
        if !self.vis.zones {
            return None;
        }
        let cache = self.zone_cache.borrow();
        let (_, fills) = cache.as_ref()?;
        // the working layer's pour first
        let mut order: Vec<&PourCache> = fills.iter().filter(|(s, n, _, _)| !n.is_empty() && self.side_visible(*s)).collect();
        order.sort_by_key(|(s, _, _, _)| *s != self.side);
        order.into_iter().find(|(_, _, shapes, _)| shapes.iter().any(|s| inside_shape(s, p))).map(|(_, n, _, _)| n.clone())
    }

    /// The pad at `p` on a layer that is shown (a few pixels of slack round it).
    pub(super) fn pad_under(&self, p: Point) -> Option<usize> {
        let tol = 3.0 / self.zoom as f64;
        self.board.pads.iter().position(|pd| {
            (pd.drill.is_some() || self.side_visible(pd.side)) && pd.covers(p, tol)
        })
    }

    /// The net a via placed at `p` is for: the one chosen in the Via tool, or, when it is left on "自動", the net of the pad, via, track or
    /// pour there (none on bare board).
    pub(super) fn via_net_at(&self, p: Point) -> String {
        match &self.via_net {
            Some(n) => n.clone(),
            None => self.net_under(p).unwrap_or_default(),
        }
    }

    /// Work out which net the pointer is on (Select tool, and the Track tool before a track is started; no drag going on).
    pub(super) fn update_net_focus(&mut self, resp: &egui::Response, rect: Rect) {
        self.hover_net = None;
        self.hover_pad = None;
        // the pad's size: in the Track tool, also while a track is drawn (to see how wide the track may be). Not in the Select tool,
        // where it would flicker over every pad the pointer passes while parts are moved; a part's lands are checked where it is made
        if self.tool == Tool::Track && !self.alt_pan && self.boxsel.is_none() && self.gdrag.is_none() && !resp.dragged()
            && let Some(pos) = resp.hover_pos()
        {
            self.hover_pad = self.pad_under(self.to_world(rect, pos)).map(|j| (j, pos));
        }
        let track_idle = self.tool == Tool::Track && self.pending.is_none() && !self.trunk_mode;
        if !(self.tool == Tool::Select || track_idle) || self.alt_pan || self.boxsel.is_some() || self.gdrag.is_some() || resp.dragged() {
            return;
        }
        let Some(pos) = resp.hover_pos() else { return };
        let net = self.net_under(self.to_world(rect, pos));
        // the window is opened from the right-click menu; while it is open a click on copper of another net switches it, a click on nothing closes it
        if self.tool == Tool::Select && self.net_win.is_some() && resp.clicked_by(egui::PointerButton::Primary) {
            self.net_win = net.clone();
        }
        self.hover_net = net.map(|n| (n, pos));
    }

    /// The glow of the net under the pointer, over the copper; else the glow of the net picked in the schematic or the 3D view.
    pub(super) fn draw_net_focus(&self, painter: &egui::Painter, rect: Rect) {
        // the pad under the pointer: its dimensions are drawn on it, and the label goes below it (clear of the dimensions)
        self.draw_pad_dims(painter, rect);
        let pad = self.hover_pad.and_then(|(j, _)| {
            let pd = self.board.pads.get(j)?;
            let below = self.to_screen(rect, Point::new(pd.pos.x, pd.pos.y - pd.shape.size().1 / 2.0));
            // the size is in the dimensions: the label says only which pin it is
            let pin = if pd.refdes.is_empty() { String::new() } else { format!("{}-{}", pd.refdes, pd.pin) };
            Some((pin, below + Vec2::new(0.0, 10.0)))
        });
        let label = |text: String, at: Pos2| {
            let galley = painter.layout_no_wrap(text, egui::FontId::proportional(14.0), Color32::BLACK);
            painter.rect_filled(Rect::from_min_size(at, galley.size() + Vec2::new(10.0, 4.0)), 3.0, HOVER);
            painter.galley(at + Vec2::new(5.0, 2.0), galley, Color32::BLACK);
        };
        if let Some((net, pos)) = self.hover_net.as_ref().map(|(n, p)| (n.as_str(), *p)) {
            self.paint_net_glow(painter, rect, net);
            match &pad {
                Some((pin, at)) if !pin.is_empty() => label(format!("{}\n{pin}", self.net_caption(net)), *at),
                Some((_, at)) => label(self.net_caption(net), *at),
                // above the pointer
                None => label(self.net_caption(net), pos + Vec2::new(14.0, -26.0)),
            }
        } else {
            if let Some(net) = self.linked.net.as_deref() {
                self.paint_net_glow(painter, rect, net);
            }
            // a track is being drawn (the net does not glow then) or the pad has no net: the pin alone
            if let Some((pin, at)) = pad.filter(|(p, _)| !p.is_empty()) {
                label(pin, at);
            }
        }
        self.draw_linked_part(painter, rect);
    }

    /// The copper of `net` (tracks, pads, vias, pours) in the glow colour.
    fn paint_net_glow(&self, painter: &egui::Painter, rect: Rect, net: &str) {
        let conn = self.cached_connectivity();
        let z = self.zoom;
        let col = HOVER;
        {
            let glow = col.gamma_multiply(0.55);
            for (i, t) in self.board.tracks.iter().enumerate().filter(|(i, t)| self.vis.tracks && self.side_visible(t.side) && conn.track_net(*i) == Some(net)) {
                let _ = i;
                painter.line_segment([self.to_screen(rect, t.a), self.to_screen(rect, t.b)], Stroke::new((t.width as f32 * z).max(1.0) + 5.0, glow));
            }
            for (j, p) in self.board.pads.iter().enumerate().filter(|(j, p)| conn.pad_net(*j) == Some(net) && (p.drill.is_some() || self.side_visible(p.side))) {
                let _ = j;
                if self.stroke_poly_pad(painter, rect, p, Stroke::new(4.0, col)) {
                    continue;
                }
                let (w, h) = p.shape.size();
                painter.rect_stroke(
                    Rect::from_center_size(self.to_screen(rect, p.pos), Vec2::new(w as f32 * z + 6.0, h as f32 * z + 6.0)),
                    0.0,
                    Stroke::new(2.5, col),
                    egui::StrokeKind::Outside,
                );
            }
            for (k, v) in self.board.vias.iter().enumerate().filter(|(k, _)| self.vis.vias && conn.via_net(*k) == Some(net)) {
                let _ = k;
                painter.circle_stroke(self.to_screen(rect, v.pos), v.diameter as f32 * z / 2.0 + 3.0, Stroke::new(2.5, col));
            }
            if let Some((key, fills)) = self.zone_cache.borrow().as_ref() {
                // the same thinned shapes as the pours are drawn from: the glow of a net with a big pour is not a hundred thousand triangles
                let lod = self.pour_lod(*key, fills);
                for (fi, (side, _, shapes, _)) in fills.iter().enumerate().filter(|(_, (s, n, _, _))| n == net && self.vis.zones && self.side_visible(*s)) {
                    let _ = side;
                    for si in 0..shapes.len() {
                        let mut mesh = egui::Mesh::default();
                        for t in &lod.tris[fi][si] {
                            let base = mesh.vertices.len() as u32;
                            for p in t {
                                mesh.colored_vertex(self.to_screen(rect, *p), col.gamma_multiply(0.22));
                            }
                            mesh.add_triangle(base, base + 1, base + 2);
                        }
                        // the outlines (the outer line and the holes) as strips of one mesh
                        for contour in &lod.outlines[fi][si] {
                            let mut pts: Vec<Pos2> = contour.iter().map(|p| self.to_screen(rect, *p)).collect();
                            if let Some(first) = pts.first().copied() {
                                pts.push(first);
                            }
                            ribbon::add_chain(&mut mesh, &pts, 2.0, col);
                        }
                        painter.add(egui::Shape::mesh(mesh));
                    }
                }
            }
        }
    }

    /// A ring round each part picked in the schematic or the 3D view (the box round its pads).
    fn draw_linked_part(&self, painter: &egui::Painter, rect: Rect) {
        for r in self.linked.parts() {
            self.ring_part(painter, rect, r);
        }
    }

    fn ring_part(&self, painter: &egui::Painter, rect: Rect, r: &str) {
        let mut bb: Option<(Point, Point)> = None;
        for p in self.board.pads.iter().filter(|p| p.refdes == r) {
            let (lo, hi) = p.shape.bounds();
            let (lo, hi) = (Point::new(p.pos.x + lo.x, p.pos.y + lo.y), Point::new(p.pos.x + hi.x, p.pos.y + hi.y));
            bb = Some(match bb {
                None => (lo, hi),
                Some((a, b)) => (Point::new(a.x.min(lo.x), a.y.min(lo.y)), Point::new(b.x.max(hi.x), b.y.max(hi.y))),
            });
        }
        let Some((lo, hi)) = bb else { return };
        let (a, b) = (self.to_screen(rect, lo), self.to_screen(rect, hi));
        painter.rect_stroke(Rect::from_two_pos(a, b).expand(6.0), 4.0, Stroke::new(2.5, HOVER), egui::StrokeKind::Outside);
    }

    /// The name shown by the pointer: a net the schematic never named (the program called it N$1) says which pins it joins, so
    /// that it can be found on the sheet.
    pub(super) fn net_caption(&self, net: &str) -> String {
        if !net.starts_with("N$") {
            return net.to_string();
        }
        let mut pins: Vec<String> = self.board.pads.iter().filter(|p| p.net == net && !p.refdes.is_empty()).map(|p| format!("{}-{}", p.refdes, p.pin)).collect();
        pins.sort();
        pins.dedup();
        if pins.is_empty() {
            return net.to_string();
        }
        let more = if pins.len() > 4 { format!(" ほか{}", pins.len() - 4) } else { String::new() };
        format!("{net} (回路図で名前のないつながり: {}{more})", pins.iter().take(4).cloned().collect::<Vec<_>>().join("・"))
    }

    /// The name of a pour in its piece (one name per piece that is large enough on the screen).
    pub(super) fn draw_pour_name(&self, painter: &egui::Painter, rect: Rect, net: &str, shape: &FillShape, tris: &[[Point; 3]]) {
        if net.is_empty() || !self.vis.nets {
            return;
        }
        let pts: Vec<Pos2> = shape.outer.iter().map(|p| self.to_screen(rect, *p)).collect();
        let bb = Rect::from_points(&pts);
        if bb.width() < 70.0 || bb.height() < 28.0 || !bb.intersects(rect) {
            return;
        }
        let Some(t) = tris.iter().max_by(|a, b| pcb_core::geom::signed_area(&a[..]).abs().total_cmp(&pcb_core::geom::signed_area(&b[..]).abs())) else { return };
        let c = Point::new((t[0].x + t[1].x + t[2].x) / 3.0, (t[0].y + t[1].y + t[2].y) / 3.0);
        painter.text(self.to_screen(rect, c), egui::Align2::CENTER_CENTER, net, egui::FontId::proportional(15.0), Color32::from_white_alpha(120));
    }
}
