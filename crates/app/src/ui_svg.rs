//! The whole window as an SVG of editable shapes, for Figma (`--ui-svg F`, the screen catalog's "SVG" button): what egui is about to
//! draw this frame (rectangles, circles, lines, paths, text), one group per egui layer (the panels, each window, each menu), in the
//! order they are painted. Text stays text (`<text>`, the glyphs' own characters at their baselines), so a designer can change it.
//! Images and the 3D view (textured meshes and paint callbacks) become grey boxes. Shapes outside their clip rectangle are left out;
//! the ones cut by it are clipped. Read with Figma's import (drag the file in): every group becomes a layer.
//!
//! With egui's AccessKit tree on for the frame (`App::ui` turns it on a frame before), a layer's shapes are nested as the widgets
//! are: the panel, its rows and groups, each button with its background and text (`tree.rs`). Without it, a group per run of shapes
//! with the same clip rectangle.

mod tree;

use eframe::egui::{self, Color32, LayerId, Order, Pos2, Rect, Shape};
use std::fmt::Write as _;

/// The SVG of everything egui has painted so far in this frame (call it at the end of the frame).
pub fn capture(ctx: &egui::Context) -> String {
    let screen = ctx.content_rect();
    let mut layers: Vec<LayerId> = ctx.memory(|m| m.layer_ids().collect());
    if !layers.contains(&LayerId::background()) {
        layers.insert(0, LayerId::background());
    }
    // in paint order; the transforms are read first (the context is locked while the shapes are read)
    let ordered: Vec<(LayerId, Option<egui::emath::TSTransform>)> = [Order::Background, Order::Middle, Order::Foreground, Order::Tooltip, Order::Debug]
        .into_iter()
        .flat_map(|order| layers.iter().filter(move |l| l.order == order).copied())
        .map(|l| (l, ctx.layer_transform_to_global(l)))
        .collect();
    let mut out = Svg { tree: tree::read(ctx), ..Default::default() };
    ctx.graphics(|g| {
        for &(layer, transform) in &ordered {
            if let Some(list) = g.get(layer) {
                out.layer(layer, transform, list.all_entries().map(|c| (c.clip_rect, &c.shape)));
            }
        }
    });
    out.finish(screen)
}

#[derive(Default)]
struct Svg {
    body: String,
    defs: String,
    clips: Vec<Rect>,
    /// The layers written, for their names ("Window 3").
    count: usize,
    /// The widgets' tree, when AccessKit was on for the frame.
    tree: Option<tree::Tree>,
}

fn color(c: Color32) -> Option<String> {
    let [r, g, b, a] = c.to_srgba_unmultiplied();
    if a == 0 {
        return None;
    }
    Some(if a == 255 { format!("#{r:02x}{g:02x}{b:02x}") } else { format!("#{r:02x}{g:02x}{b:02x}\" fill-opacity=\"{:.3}", f32::from(a) / 255.0) })
}

/// ` fill="…"` (or `fill="none"`).
fn fill(c: Color32) -> String {
    color(c).map_or_else(|| " fill=\"none\"".to_string(), |s| format!(" fill=\"{s}\""))
}

/// ` stroke="…" stroke-width="…"`, nothing for no stroke.
fn stroke(c: Color32, width: f32) -> String {
    match color(c) {
        Some(s) if width > 0.0 => format!(" stroke=\"{}\" stroke-width=\"{width:.2}\"", s.replace("fill-opacity", "stroke-opacity")),
        _ => String::new(),
    }
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn points(p: &[Pos2]) -> String {
    p.iter().map(|p| format!("{:.1},{:.1}", p.x, p.y)).collect::<Vec<_>>().join(" ")
}

/// A layer's name in Figma: what kind of layer, and its number.
fn layer_name(layer: LayerId, n: usize) -> String {
    let kind = match layer.order {
        Order::Background => "パネル",
        Order::Middle => "窓",
        Order::Foreground => "前面",
        Order::Tooltip => "説明",
        Order::Debug => "デバッグ",
    };
    format!("{kind} {n}")
}

impl Svg {
    fn layer<'a>(&mut self, layer: LayerId, transform: Option<egui::emath::TSTransform>, shapes: impl Iterator<Item = (Rect, &'a Shape)>) {
        let inner = if self.tree.is_some() { self.nested(layer, shapes) } else { self.by_clip(shapes) };
        if inner.is_empty() {
            return;
        }
        self.count += 1;
        let t = transform.filter(|t| *t != egui::emath::TSTransform::IDENTITY).map_or(String::new(), |t| {
            format!(" transform=\"matrix({s} 0 0 {s} {:.1} {:.1})\"", t.translation.x, t.translation.y, s = t.scaling)
        });
        let _ = writeln!(self.body, "<g id=\"{}\"{t}>\n{inner}</g>", esc(&layer_name(layer, self.count)));
    }

    /// The layer's shapes nested as its widgets (`tree.rs`).
    fn nested<'a>(&mut self, layer: LayerId, shapes: impl Iterator<Item = (Rect, &'a Shape)>) -> String {
        fn flat<'a>(clip: Rect, s: &'a Shape, out: &mut Vec<(Rect, &'a Shape)>) {
            match s {
                Shape::Vec(v) => v.iter().for_each(|s| flat(clip, s, out)),
                s => out.push((clip, s)),
            }
        }
        let mut all = vec![];
        for (clip, s) in shapes {
            flat(clip, s, &mut all);
        }
        let mut svgs = vec![];
        let mut owners = vec![];
        for (clip, s) in all {
            let mut one = String::new();
            self.shape(&mut one, clip, s);
            if one.is_empty() {
                continue;
            }
            owners.push(self.tree.as_ref().and_then(|t| t.owner(layer, s.visual_bounding_rect().intersect(clip))));
            svgs.push(one);
        }
        self.tree.as_ref().map_or_else(String::new, |t| tree::nest(t, layer, &svgs, &owners))
    }

    fn by_clip<'a>(&mut self, shapes: impl Iterator<Item = (Rect, &'a Shape)>) -> String {
        // inside a layer, a group per run of shapes with the same clip rectangle: each panel, scroll area and plot has its own
        let mut inner = String::new();
        let mut part = String::new();
        let mut part_clip: Option<Rect> = None;
        let mut parts = 0;
        let mut close = |inner: &mut String, part: &mut String, clip: Option<Rect>| {
            if let Some(c) = clip.filter(|_| !part.is_empty()) {
                parts += 1;
                let _ = write!(inner, "<g id=\"区画 {parts} ({:.0}×{:.0})\">\n{part}</g>\n", c.width(), c.height());
            }
            part.clear();
        };
        for (clip, shape) in shapes {
            if part_clip != Some(clip) {
                close(&mut inner, &mut part, part_clip);
                part_clip = Some(clip);
            }
            self.shape(&mut part, clip, shape);
        }
        close(&mut inner, &mut part, part_clip);
        inner
    }

    /// One shape, clipped by its clip rectangle when it reaches over it.
    fn shape(&mut self, out: &mut String, clip: Rect, shape: &Shape) {
        if let Shape::Vec(v) = shape {
            for s in v {
                self.shape(out, clip, s);
            }
            return;
        }
        let bounds = shape.visual_bounding_rect();
        if !bounds.is_positive() && !matches!(shape, Shape::LineSegment { .. }) || !clip.intersects(bounds.expand(1.0)) {
            return;
        }
        let mut s = String::new();
        draw(&mut s, shape);
        if s.is_empty() {
            return;
        }
        if clip.contains_rect(bounds) {
            out.push_str(&s);
        } else {
            let id = match self.clips.iter().position(|c| *c == clip) {
                Some(i) => i,
                None => {
                    self.clips.push(clip);
                    let _ = writeln!(self.defs, "<clipPath id=\"c{}\"><rect x=\"{:.1}\" y=\"{:.1}\" width=\"{:.1}\" height=\"{:.1}\"/></clipPath>", self.clips.len() - 1, clip.min.x, clip.min.y, clip.width(), clip.height());
                    self.clips.len() - 1
                }
            };
            let _ = writeln!(out, "<g clip-path=\"url(#c{id})\">{}</g>", s.trim_end());
        }
    }

    fn finish(self, screen: Rect) -> String {
        let (w, h) = (screen.width(), screen.height());
        format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w:.0}\" height=\"{h:.0}\" viewBox=\"{:.0} {:.0} {w:.0} {h:.0}\">\n<defs>\n{}</defs>\n{}</svg>\n",
            screen.min.x, screen.min.y, self.defs, self.body
        )
    }
}

/// The SVG element of one shape (not a `Shape::Vec`).
fn draw(s: &mut String, shape: &Shape) {
    match shape {
        Shape::Rect(r) => {
            let rect = r.rect;
            let rad = f32::from(r.corner_radius.nw.max(r.corner_radius.ne).max(r.corner_radius.sw).max(r.corner_radius.se));
            let rx = if rad > 0.0 { format!(" rx=\"{rad:.1}\"") } else { String::new() };
            let _ = writeln!(s, "<rect x=\"{:.1}\" y=\"{:.1}\" width=\"{:.1}\" height=\"{:.1}\"{rx}{}{}/>", rect.min.x, rect.min.y, rect.width(), rect.height(), fill(r.fill), stroke(r.stroke.color, r.stroke.width));
        }
        Shape::Circle(c) => {
            let _ = writeln!(s, "<circle cx=\"{:.1}\" cy=\"{:.1}\" r=\"{:.1}\"{}{}/>", c.center.x, c.center.y, c.radius, fill(c.fill), stroke(c.stroke.color, c.stroke.width));
        }
        Shape::Ellipse(e) => {
            let _ = writeln!(s, "<ellipse cx=\"{:.1}\" cy=\"{:.1}\" rx=\"{:.1}\" ry=\"{:.1}\"{}{}/>", e.center.x, e.center.y, e.radius.x, e.radius.y, fill(e.fill), stroke(e.stroke.color, e.stroke.width));
        }
        Shape::LineSegment { points: p, stroke: st } => {
            let _ = writeln!(s, "<line x1=\"{:.1}\" y1=\"{:.1}\" x2=\"{:.1}\" y2=\"{:.1}\"{}/>", p[0].x, p[0].y, p[1].x, p[1].y, stroke(st.color, st.width));
        }
        Shape::Path(p) => {
            let c = match &p.stroke.color {
                egui::epaint::ColorMode::Solid(c) => *c,
                _ => Color32::GRAY,
            };
            let tag = if p.closed { "polygon" } else { "polyline" };
            let f = if p.closed { fill(p.fill) } else { " fill=\"none\"".into() };
            let _ = writeln!(s, "<{tag} points=\"{}\"{f}{}/>", points(&p.points), stroke(c, p.stroke.width));
        }
        Shape::QuadraticBezier(b) => {
            let st = match &b.stroke.color {
                egui::epaint::ColorMode::Solid(c) => stroke(*c, b.stroke.width),
                _ => String::new(),
            };
            let _ = writeln!(s, "<polyline points=\"{}\" fill=\"none\"{st}/>", points(&b.flatten(Some(0.5))));
        }
        Shape::CubicBezier(b) => {
            let st = match &b.stroke.color {
                egui::epaint::ColorMode::Solid(c) => stroke(*c, b.stroke.width),
                _ => String::new(),
            };
            let _ = writeln!(s, "<polyline points=\"{}\" fill=\"none\"{st}/>", points(&b.flatten(Some(0.5))));
        }
        Shape::Text(t) => text(s, t),
        Shape::Mesh(m) => {
            let r = m.calc_bounds();
            if m.texture_id != egui::TextureId::default() {
                // an image: a grey box of its size
                let _ = writeln!(s, "<rect x=\"{:.1}\" y=\"{:.1}\" width=\"{:.1}\" height=\"{:.1}\" fill=\"#808080\" fill-opacity=\"0.3\"><title>画像</title></rect>", r.min.x, r.min.y, r.width(), r.height());
                return;
            }
            // coloured triangles (gradients, plots): one path in the colour of the first vertex
            let Some(c) = m.vertices.first().map(|v| v.color) else { return };
            let mut d = String::new();
            for &[i, j, k] in m.indices.as_chunks::<3>().0 {
                let p = |i: u32| m.vertices[i as usize].pos;
                let (a, b, c) = (p(i), p(j), p(k));
                let _ = write!(d, "M{:.1} {:.1}L{:.1} {:.1}L{:.1} {:.1}Z", a.x, a.y, b.x, b.y, c.x, c.y);
            }
            let _ = writeln!(s, "<path d=\"{d}\"{}/>", fill(c));
        }
        Shape::Callback(cb) => {
            let r = cb.rect;
            let _ = writeln!(s, "<rect x=\"{:.1}\" y=\"{:.1}\" width=\"{:.1}\" height=\"{:.1}\" fill=\"#404040\"><title>3D</title></rect>", r.min.x, r.min.y, r.width(), r.height());
        }
        Shape::Noop | Shape::Vec(_) => {}
    }
}

/// A text shape: one `<text>` per run of glyphs of the same section on a row, at the glyphs' baseline.
fn text(s: &mut String, t: &egui::epaint::TextShape) {
    let job = &t.galley.job;
    // the section of each character of the job's text (the glyphs follow the text, a row's `\n` is not a glyph)
    let section_of = |char_index: usize| -> usize {
        let byte = job.text.char_indices().nth(char_index).map_or(job.text.len(), |(b, _)| b);
        job.sections.iter().position(|sec| sec.byte_range.contains(&egui::epaint::text::ByteIndex(byte))).unwrap_or(job.sections.len().saturating_sub(1))
    };
    let mut ci = 0;
    for row in &t.galley.rows {
        let mut run: Option<(usize, Pos2, String)> = None;
        let mut flush = |run: &mut Option<(usize, Pos2, String)>| {
            if let Some((sec, pos, txt)) = run.take()
                && !txt.trim().is_empty()
                && let Some(section) = job.sections.get(sec)
            {
                let f = &section.format;
                let mut c = if f.color == Color32::PLACEHOLDER { t.fallback_color } else { f.color };
                if let Some(o) = t.override_text_color {
                    c = o;
                }
                let family = if f.font_id.family == egui::FontFamily::Monospace { "BIZ UDGothic, monospace" } else { "BIZ UDGothic, Meiryo, sans-serif" };
                let _ = writeln!(s, "<text x=\"{:.1}\" y=\"{:.1}\" font-family=\"{family}\" font-size=\"{:.1}\" xml:space=\"preserve\"{}>{}</text>", pos.x, pos.y, f.font_id.size, fill(c), esc(&txt));
            }
        };
        for g in &row.row.glyphs {
            let sec = section_of(ci);
            ci += 1;
            let at = t.pos + row.pos.to_vec2() + g.pos.to_vec2();
            match &mut run {
                Some((s0, _, txt)) if *s0 == sec => txt.push(g.chr),
                _ => {
                    flush(&mut run);
                    run = Some((sec, at, g.chr.to_string()));
                }
            }
        }
        flush(&mut run);
        if row.ends_with_newline {
            ci += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A frame with a panel, a button and a window: the SVG has a group per layer, their rectangles and their text.
    #[test]
    fn a_frame_becomes_groups_of_shapes_and_text() {
        let ctx = egui::Context::default();
        let mut svg = String::new();
        // two frames: a window measures itself on the first and is painted on the second
        for _ in 0..2 {
            let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(800.0, 600.0))), ..Default::default() };
            let mut output = ctx.run_ui(input, |ui| {
                egui::CentralPanel::default().show(ui, |ui| {
                    let _ = ui.button("Run & see");
                    ui.label("電圧 <5 V>");
                });
                egui::Window::new("Win").show(ui.ctx(), |ui| ui.label("inside"));
                svg = capture(ui.ctx());
            });
            output.textures_delta.clear();
        }
        assert!(svg.starts_with("<svg"), "{svg}");
        assert!(svg.contains("Run &amp; see"), "{svg}");
        assert!(svg.contains("電圧 &lt;5 V&gt;"), "{svg}");
        assert!(svg.contains(">inside</text>"), "{svg}");
        assert!(svg.contains("<g id=\"パネル 1\""), "{svg}");
        assert!(svg.contains("<g id=\"窓 "), "{svg}");
        assert!(svg.contains("<rect"), "{svg}");
        assert!(svg.contains("<g id=\"区画 1 ("), "{svg}");
    }

    /// With AccessKit on, the shapes nest as the widgets do: a button's background and its text in the button's group, inside the
    /// row it is in, inside the panel; the window's label inside the window's layer.
    #[test]
    fn with_the_widgets_tree_the_groups_nest() {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let mut svg = String::new();
        for _ in 0..2 {
            let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(800.0, 600.0))), ..Default::default() };
            let mut output = ctx.run_ui(input, |ui| {
                egui::CentralPanel::default().show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let _ = ui.button("Run");
                        let mut on = true;
                        ui.checkbox(&mut on, "Hints");
                    });
                    ui.label("alone");
                });
                egui::Window::new("Win").show(ui.ctx(), |ui| ui.label("inside"));
                svg = capture(ui.ctx());
            });
            output.textures_delta.clear();
        }
        let button = svg.find("<g id=\"ボタン: Run (").expect(&svg);
        let check = svg.find("<g id=\"チェックボックス: Hints (").expect(&svg);
        // the button's group holds its background and its text
        let body = &svg[button..check];
        assert!(body.contains("<rect") && body.contains(">Run</text>"), "{body}");
        // the row of the two is a group of its own, and the label beside it is not in it
        let row = svg[..button].rfind("<g id=\"組").expect(&svg);
        let row_end = row + svg[row..].find(">Hints</text>").unwrap();
        assert!(!svg[row..row_end].contains(">alone</text>"), "{svg}");
        assert!(svg.contains("文字: alone") && svg.contains("文字: inside"), "{svg}");
        assert!(!svg.contains("区画"), "no groups by clip rectangle when the tree is there");
    }
}
