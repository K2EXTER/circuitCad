//! What the inspector draws and checks beside the rules: the gaps around the widget picked (like a browser's box model) and the
//! colours that are hard to read (WCAG: 4.5:1 for text against its ground).

use eframe::egui::{self, Color32, Rect};

/// Text needs this much contrast against its ground (WCAG 1.4.3).
pub const TEXT_CONTRAST: f32 = 4.5;

/// How far the nearest thing is on each side of `rect` (left, right, up, down): another widget in the same band, or the scope's
/// edge. Each is the gap's line (from `rect`'s edge to the other's) and its length.
pub fn gaps(rect: Rect, others: &[Rect], scope: Rect) -> Vec<([egui::Pos2; 2], f32)> {
    let mut out = vec![];
    let overlap = |a: (f32, f32), b: (f32, f32)| a.0.max(b.0) < a.1.min(b.1);
    let ys = (rect.top(), rect.bottom());
    let xs = (rect.left(), rect.right());
    let cy = rect.center().y;
    let cx = rect.center().x;
    let near = |dists: &mut dyn Iterator<Item = f32>, edge: f32| dists.filter(|d| *d >= 0.0).fold(edge, f32::min);
    // left and right: the widgets beside it (overlapping its rows)
    let side: Vec<&Rect> = others.iter().filter(|o| **o != rect && overlap((o.top(), o.bottom()), ys)).collect();
    let left = near(&mut side.iter().map(|o| rect.left() - o.right()), rect.left() - scope.left());
    let right = near(&mut side.iter().map(|o| o.left() - rect.right()), scope.right() - rect.right());
    let col: Vec<&Rect> = others.iter().filter(|o| **o != rect && overlap((o.left(), o.right()), xs)).collect();
    let up = near(&mut col.iter().map(|o| rect.top() - o.bottom()), rect.top() - scope.top());
    let down = near(&mut col.iter().map(|o| o.top() - rect.bottom()), scope.bottom() - rect.bottom());
    for (line, d) in [
        ([egui::pos2(rect.left() - left, cy), egui::pos2(rect.left(), cy)], left),
        ([egui::pos2(rect.right(), cy), egui::pos2(rect.right() + right, cy)], right),
        ([egui::pos2(cx, rect.top() - up), egui::pos2(cx, rect.top())], up),
        ([egui::pos2(cx, rect.bottom()), egui::pos2(cx, rect.bottom() + down)], down),
    ] {
        if d >= 0.0 {
            out.push((line, d));
        }
    }
    out
}

/// The gaps drawn over the screen: the scope's edge, the other widgets in it, the picked one, and a measured line to the nearest
/// thing on each side with its length in points.
pub fn draw_gaps(ctx: &egui::Context, picked: Rect, scope: Rect, others: &[Rect]) {
    let p = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::new("style_picked")));
    let orange = Color32::from_rgb(240, 150, 40);
    let blue = Color32::from_rgb(90, 170, 240);
    p.rect_stroke(scope, 0.0, egui::Stroke::new(1.0, orange), egui::StrokeKind::Outside);
    for o in others.iter().filter(|o| **o != picked) {
        p.rect_filled(*o, 0.0, blue.gamma_multiply(0.12));
        p.rect_stroke(*o, 0.0, egui::Stroke::new(1.0, blue.gamma_multiply(0.6)), egui::StrokeKind::Inside);
    }
    p.rect_filled(picked, 0.0, blue.gamma_multiply(0.3));
    for ([a, b], d) in gaps(picked, others, scope) {
        if d < 0.5 {
            continue;
        }
        p.line_segment([a, b], egui::Stroke::new(1.5, orange));
        let g = p.layout_no_wrap(crate::style::sheet::number_text(d), egui::FontId::monospace(11.0), Color32::WHITE);
        let at = a + (b - a) / 2.0 + if a.y == b.y { egui::vec2(-g.size().x / 2.0, -g.size().y - 2.0) } else { egui::vec2(3.0, -g.size().y / 2.0) };
        p.rect_filled(Rect::from_min_size(at, g.size()).expand(1.5), 2.0, orange.gamma_multiply(0.9));
        p.galley(at, g, Color32::WHITE);
    }
}

/// The text colours of the panels against their grounds that are under 4.5:1: (the text's token, the ground's token, the ratio).
pub fn hard_to_read(v: &egui::Visuals) -> Vec<(&'static str, &'static str, f32)> {
    let texts = [
        ("text", v.text_color()),
        ("weak-text", v.weak_text_color()),
        ("ok", crate::theme::ok()),
        ("warn", crate::theme::warn()),
        ("error", crate::theme::error()),
        ("info", crate::theme::info()),
        ("highlight", crate::theme::highlight()),
    ];
    let grounds = [("panel-fill", v.panel_fill), ("window-fill", v.window_fill)];
    let mut out = vec![];
    for (t, tc) in texts {
        for (g, gc) in grounds {
            let r = crate::canvas_theme::contrast(tc, gc);
            if r < TEXT_CONTRAST {
                out.push((t, g, r));
            }
        }
    }
    // the words on a button against the button
    let r = crate::canvas_theme::contrast(v.text_color(), v.widgets.inactive.weak_bg_fill);
    if r < TEXT_CONTRAST {
        out.push(("text", "widget-fill", r));
    }
    out
}

/// A colour of a rule against what it is read on: `color` against the scope's `background` (else the window's or the panel's
/// ground), `fill` against the text on it. The ratio when under 4.5:1.
pub fn rule_contrast(prop: &str, value: Color32, applied: &std::collections::HashMap<String, super::sheet::Applied>, v: &egui::Visuals, in_window: bool) -> Option<f32> {
    let get = |k: &str| applied.get(k).and_then(|a| super::color_of(&a.value));
    let r = match prop {
        "color" => crate::canvas_theme::contrast(value, get("background").unwrap_or(if in_window { v.window_fill } else { v.panel_fill })),
        "fill" => crate::canvas_theme::contrast(get("color").unwrap_or(v.text_color()), value),
        _ => return None,
    };
    (r < TEXT_CONTRAST).then_some(r)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_gaps_go_to_the_nearest_neighbour_or_the_edge() {
        let r = |x: f32, y: f32, w: f32, h: f32| Rect::from_min_size(egui::pos2(x, y), egui::vec2(w, h));
        let scope = r(0.0, 0.0, 200.0, 100.0);
        let me = r(50.0, 40.0, 40.0, 20.0);
        // one to the right in the same row, one above in the same column, one far off in neither
        let others = [me, r(98.0, 42.0, 30.0, 16.0), r(55.0, 10.0, 20.0, 25.0), r(150.0, 80.0, 10.0, 10.0)];
        let g: Vec<f32> = gaps(me, &others, scope).into_iter().map(|(_, d)| d).collect();
        assert_eq!(g, vec![50.0, 8.0, 5.0, 40.0], "left to the edge, right to the neighbour, up to the one above, down to the edge");
    }

    #[test]
    fn the_shipped_colours_are_readable_and_a_dark_one_is_not() {
        let mut s = egui::Style::default();
        crate::theme::apply(&mut s);
        assert_eq!(hard_to_read(&s.visuals), vec![], "the built-in sheet");
        let mut v = egui::Visuals::dark();
        v.panel_fill = Color32::from_gray(26);
        let applied = std::collections::HashMap::new();
        assert!(rule_contrast("color", Color32::from_gray(60), &applied, &v, false).is_some_and(|r| r < 2.0));
        assert_eq!(rule_contrast("color", Color32::WHITE, &applied, &v, false), None);
    }
}
