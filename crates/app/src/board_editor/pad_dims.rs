//! The size of the pad under the pointer drawn on the pad itself, the way a CAD drawing is dimensioned: extension lines from the
//! pad's edges, a dimension line with arrows and the length over it (width above, height on the right, turned upright), a diameter
//! line across a round pad, a leader to the hole and to a rounded corner. In screen pixels, so it reads the same at any zoom.

use super::*;

pub(crate) const COL: Color32 = Color32::from_rgb(120, 175, 235);
/// How far (px) the dimension line is from the pad's edge, and how far the extension lines run past it.
const GAP: f32 = 14.0;
const OVERSHOOT: f32 = 4.0;
const ARROW: f32 = 8.0;
const FONT: f32 = 14.0;

/// A length in mm with as many decimals as it has (up to 3).
pub(crate) fn mm(v: f64) -> String {
    let s = format!("{v:.3}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

impl BoardEditor {
    /// The dimensions of the pad under the pointer (`hover_pad`).
    pub(super) fn draw_pad_dims(&self, painter: &egui::Painter, rect: Rect) {
        let Some((j, _)) = self.hover_pad else { return };
        let Some(pd) = self.board.pads.get(j) else { return };
        // the ways (on the screen) the tracks on this pad leave it: the lines of the dimensions keep off them
        let leaving: Vec<Vec2> = self
            .board
            .tracks
            .iter()
            .filter(|t| self.side_visible(t.side) && (pd.drill.is_some() || t.side == pd.side))
            .filter_map(|t| {
                let on = |p: Point| pd.covers(p, 0.0);
                let other = if on(t.a) { t.b } else if on(t.b) { t.a } else { return None };
                let v = Vec2::new((other.x - pd.pos.x) as f32, -(other.y - pd.pos.y) as f32);
                (v.length() > 1e-6).then(|| v.normalized())
            })
            .collect();
        draw(painter, self.to_screen(rect, pd.pos), self.zoom, &pd.shape, pd.drill, &leaving);
    }
}

/// The dimensions of a pad of `shape` (and its hole) drawn round its centre `c` on the screen, `z` px to the mm. `leaving`: the ways
/// out of the pad (unit vectors on the screen) the leaders keep off (the tracks on it, the pads beside it).
pub(crate) fn draw(painter: &egui::Painter, c: Pos2, z: f32, shape: &PadShape, drill: Option<f64>, leaving: &[Vec2]) {
    // (a polygon's position is not always the middle of its box, which is what is measured)
    let (lo, hi) = shape.bounds();
    let c = c + Vec2::new((lo.x + hi.x) as f32, -(lo.y + hi.y) as f32) * z / 2.0;
    let (w, h) = (hi.x - lo.x, hi.y - lo.y);
    let (sw, sh) = (w as f32 * z, h as f32 * z);
    let stroke = Stroke::new(1.2, COL);
    // how clear a way out is of the tracks (the cosine of the nearest one's angle, less is clearer)
    let crowd = |u: Vec2| leaving.iter().map(|t| t.dot(u)).fold(-1.0f32, f32::max);
    let diag = |x: f32, y: f32| Vec2::new(x, y).normalized();
    // a round pad: the diameter on the diagonal whose two ends are clearer, pointing up to the text; the hole's leader on the other
    let (circle_axis, hole_dir) = {
        let (a, b) = (diag(1.0, -1.0), diag(-1.0, -1.0));
        let axis = if crowd(a).max(crowd(-a)) <= crowd(b).max(crowd(-b)) { a } else { b };
        let other = Vec2::new(-axis.y, axis.x);
        let hole = if crowd(other) <= crowd(-other) { other } else { -other };
        (if crowd(axis) <= crowd(-axis) { axis } else { -axis }, hole)
    };
    match *shape {
        PadShape::Circle { d } => {
            // across the pad on the diagonal that the tracks leaving it keep clear of, the text at the outer end of the line (a
            // leader beyond the circle)
            let r = d as f32 * z / 2.0;
            let u = circle_axis;
            let (a, b) = (c - u * r, c + u * r);
            if 2.0 * r >= 2.0 * ARROW + 6.0 {
                painter.line_segment([a, b + u * 18.0], stroke);
                arrow(painter, a, -u);
                arrow(painter, b, u);
            } else {
                // too small for the arrows inside: they are outside, pointing in (the line runs on through the pad to the text)
                painter.line_segment([a - u * (ARROW + 6.0), b + u * 18.0], stroke);
                arrow(painter, a, u);
                arrow(painter, b, -u);
            }
            let end = b + u * 18.0;
            let side = if u.x >= 0.0 { 1.0 } else { -1.0 };
            painter.line_segment([end, end + Vec2::new(10.0 * side, 0.0)], stroke);
            let align = if side > 0.0 { egui::Align2::LEFT_CENTER } else { egui::Align2::RIGHT_CENTER };
            text(painter, end + Vec2::new(12.0 * side, 0.0), align, &format!("φ{}", mm(d)), 0.0);
        }
        _ => {
            let pad = Rect::from_center_size(c, Vec2::new(sw, sh));
            // the width, above the pad
            let y = pad.top() - GAP;
            painter.line_segment([pad.left_top() - Vec2::new(0.0, 2.0), Pos2::new(pad.left(), y - OVERSHOOT)], stroke);
            painter.line_segment([pad.right_top() - Vec2::new(0.0, 2.0), Pos2::new(pad.right(), y - OVERSHOOT)], stroke);
            dim_line(painter, Pos2::new(pad.left(), y), Pos2::new(pad.right(), y));
            text(painter, Pos2::new(c.x, y - 3.0), egui::Align2::CENTER_BOTTOM, &mm(w), 0.0);
            // the height, right of the pad, the text upright along the line
            let x = pad.right() + GAP;
            painter.line_segment([pad.right_top() + Vec2::new(2.0, 0.0), Pos2::new(x + OVERSHOOT, pad.top())], stroke);
            painter.line_segment([pad.right_bottom() + Vec2::new(2.0, 0.0), Pos2::new(x + OVERSHOOT, pad.bottom())], stroke);
            dim_line(painter, Pos2::new(x, pad.top()), Pos2::new(x, pad.bottom()));
            text(painter, Pos2::new(x + 3.0, c.y), egui::Align2::CENTER_TOP, &mm(h), -std::f32::consts::FRAC_PI_2);
            // a rounded corner: a leader from its arc (top left) out to the upper left
            let cr = shape.corner_radius();
            if cr > 1e-6 && !matches!(shape, PadShape::Oval { .. }) {
                let rr = cr as f32 * z;
                let centre = pad.left_top() + Vec2::new(rr, rr);
                let u = Vec2::new(-1.0, -1.0).normalized();
                let on_arc = centre + u * rr;
                let elbow = on_arc + u * 22.0;
                painter.line_segment([on_arc, elbow], stroke);
                arrow(painter, on_arc, -u);
                painter.line_segment([elbow, elbow - Vec2::new(10.0, 0.0)], stroke);
                text(painter, elbow - Vec2::new(12.0, 0.0), egui::Align2::RIGHT_CENTER, &format!("R{}", mm(cr)), 0.0);
            }
        }
    }
    // the hole: a leader from its edge out past the pad. On a round pad across the diameter's line, on the clearer side; on
    // a rectangular one down to the left (the width and height are above and to the right, the pin's label below to the right)
    if let Some(d) = drill {
        let r = d as f32 * z / 2.0;
        let u = if matches!(shape, PadShape::Circle { .. }) { hole_dir } else { diag(-1.0, 1.0) };
        let on_edge = c + u * r;
        // to the pad's outline along the leader (the circle, or the box's corner), then on beyond it
        let to_outline = if matches!(shape, PadShape::Circle { .. }) { sw / 2.0 } else { sw.max(sh) / 2.0 * std::f32::consts::SQRT_2 };
        let elbow = on_edge + u * ((to_outline - r).max(0.0) + 16.0);
        painter.line_segment([on_edge, elbow], stroke);
        arrow(painter, on_edge, -u);
        let side = if u.x >= 0.0 { 1.0 } else { -1.0 };
        painter.line_segment([elbow, elbow + Vec2::new(10.0 * side, 0.0)], stroke);
        let align = if side > 0.0 { egui::Align2::LEFT_CENTER } else { egui::Align2::RIGHT_CENTER };
        text(painter, elbow + Vec2::new(12.0 * side, 0.0), align, &i18n::trf!("穴 φ{}", mm(d)), 0.0);
    }
}

/// A dimension line from `a` to `b` with an arrow at each end pointing out to the extension lines. Too short for the arrows
/// between them, the arrows are outside, pointing in (as in a drawing).
pub(crate) fn dim_line(painter: &egui::Painter, a: Pos2, b: Pos2) {
    dim_line_in(painter, a, b, COL);
}

/// The same in another colour.
pub(crate) fn dim_line_in(painter: &egui::Painter, a: Pos2, b: Pos2, col: Color32) {
    let stroke = Stroke::new(1.2, col);
    let v = b - a;
    let len = v.length();
    if len < 1e-3 {
        return;
    }
    let u = v / len;
    if len >= 2.0 * ARROW + 4.0 {
        painter.line_segment([a, b], stroke);
        arrow_in(painter, a, -u, col);
        arrow_in(painter, b, u, col);
    } else {
        painter.line_segment([a - u * (ARROW + 8.0), b + u * (ARROW + 8.0)], stroke);
        arrow_in(painter, a, u, col);
        arrow_in(painter, b, -u, col);
    }
}

/// A filled arrow head with its tip at `tip`, pointing along `dir`.
fn arrow(painter: &egui::Painter, tip: Pos2, dir: Vec2) {
    arrow_in(painter, tip, dir, COL);
}

fn arrow_in(painter: &egui::Painter, tip: Pos2, dir: Vec2, col: Color32) {
    let back = tip - dir * ARROW;
    let side = Vec2::new(-dir.y, dir.x) * (ARROW * 0.35);
    painter.add(egui::Shape::convex_polygon(vec![tip, back + side, back - side], col, Stroke::NONE));
}

/// The text of a dimension on a dark plate (the copper under it is busy), anchored at `at`; `angle` turns it about that point
/// (−90°: upright, reading from below).
pub(crate) fn text(painter: &egui::Painter, at: Pos2, align: egui::Align2, s: &str, angle: f32) {
    text_in(painter, at, align, s, angle, COL);
}

/// The same in another colour.
pub(crate) fn text_in(painter: &egui::Painter, at: Pos2, align: egui::Align2, s: &str, angle: f32, col: Color32) {
    let galley = painter.layout_no_wrap(s.to_string(), egui::FontId::proportional(FONT), col);
    let size = galley.size();
    // the corner of the unturned text box, from the anchor
    let off = align.pos_in_rect(&Rect::from_min_size(Pos2::ZERO, size)).to_vec2();
    let (co, si) = (angle.cos(), angle.sin());
    let turn = |v: Vec2| Vec2::new(v.x * co - v.y * si, v.x * si + v.y * co);
    let corner = at - turn(off);
    let plate: Vec<Pos2> = [Vec2::new(-2.0, -1.0), Vec2::new(size.x + 2.0, -1.0), Vec2::new(size.x + 2.0, size.y + 1.0), Vec2::new(-2.0, size.y + 1.0)]
        .into_iter()
        .map(|v| corner + turn(v))
        .collect();
    painter.add(egui::Shape::convex_polygon(plate, Color32::from_black_alpha(170), Stroke::NONE));
    painter.add(egui::epaint::TextShape::new(corner, galley, col).with_angle(angle));
}
