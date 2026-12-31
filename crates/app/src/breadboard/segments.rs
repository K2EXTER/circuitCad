//! What a display on the breadboard shows while it runs: the digits of a 7-segment display from the currents of the LEDs inside its model
//! (so whatever drives it: resistors, a 74HC595, a MAX7219), and the colour of a WS2812B.

use super::*;

/// The segments in the order they are drawn, as the models name their LEDs (`Da`, `Dg2`).
const SEGMENTS: [&str; 8] = ["a", "b", "c", "d", "e", "f", "g", "dp"];

/// The LEDs of a 7-segment display by the running circuit's names (`LED1.Da2`), eight for each digit from the left; empty for another part.
pub(super) fn leds(c: &sch_core::Component) -> Vec<[String; 8]> {
    let Some(m) = c.custom.as_ref().and_then(|s| s.sim.as_ref()) else { return vec![] };
    let has = |n: &str| m.text.lines().any(|l| l.split_whitespace().next() == Some(n));
    let digit = |d: &str| SEGMENTS.iter().all(|s| has(&format!("D{s}{d}"))).then(|| SEGMENTS.map(|s| format!("{}.D{s}{d}", c.refdes)));
    match digit("") {
        Some(one) => vec![one],
        None => (1..=8).map_while(|k| digit(&k.to_string())).collect(),
    }
}

/// The digits over the display's body, each segment as bright as its LED's mean current (all of it at 4 mA, as the eye sees it).
pub(super) fn draw_digits(painter: &egui::Painter, rect: Rect, digits: &[[String; 8]], current: impl Fn(&str) -> f64, pitch: f32) {
    if digits.is_empty() {
        return;
    }
    let h = (rect.height() * 0.62).min(pitch * 4.5);
    let (w, gap) = (h * 0.5, h * 0.28);
    let total = digits.len() as f32 * (w + gap) + gap;
    let face = Rect::from_center_size(rect.center(), Vec2::new(total, h + gap * 1.4));
    painter.rect(face, 3.0, Color32::from_rgb(24, 22, 24), Stroke::new(1.0, Color32::from_gray(90)), egui::StrokeKind::Middle);
    for (k, leds) in digits.iter().enumerate() {
        let o = Pos2::new(face.left() + gap + k as f32 * (w + gap), face.center().y - h / 2.0);
        let at = |x: f32, y: f32| Pos2::new(o.x + x * w, o.y + y * h);
        let ends = [((0.0, 0.0), (1.0, 0.0)), ((1.0, 0.0), (1.0, 0.5)), ((1.0, 0.5), (1.0, 1.0)), ((0.0, 1.0), (1.0, 1.0)), ((0.0, 0.5), (0.0, 1.0)), ((0.0, 0.0), (0.0, 0.5)), ((0.0, 0.5), (1.0, 0.5))];
        for (name, seg) in leds.iter().zip(ends.iter().map(Some).chain([None])) {
            let bright = (current(name).max(0.0) / 4e-3).sqrt().min(1.0) as f32;
            let dark = Color32::from_rgb(58, 38, 38);
            let colour = Color32::from_rgb((58.0 + 197.0 * bright) as u8, (38.0 + 30.0 * bright) as u8, (38.0 + 8.0 * bright) as u8);
            let colour = if bright > 0.05 { colour } else { dark };
            match seg {
                Some(((x0, y0), (x1, y1))) => {
                    let (a, b) = (at(*x0, *y0), at(*x1, *y1));
                    let inset = (b - a).normalized() * h * 0.05;
                    painter.line_segment([a + inset, b - inset], Stroke::new(h * 0.09, colour));
                }
                None => {
                    painter.circle_filled(at(1.0, 1.0) + Vec2::new(gap * 0.45, 0.0), h * 0.055, colour);
                }
            }
        }
    }
}

/// A WS2812B's light in its colour: a spot on the part, and a glow round it as bright as the brightest of the three.
pub(super) fn draw_colour(painter: &egui::Painter, rect: Rect, [r, g, b]: [u8; 3], pitch: f32) {
    let top = r.max(g).max(b);
    if top == 0 {
        return;
    }
    // the eye sees a small number much brighter than its share
    let full = |v: u8| (v as f32 / top as f32 * 255.0) as u8;
    let bright = (top as f32 / 255.0).sqrt();
    let colour = Color32::from_rgb(full(r), full(g), full(b));
    let c = rect.center();
    for k in 0..4 {
        painter.circle_filled(c, pitch * (0.9 + 0.5 * k as f32), colour.gamma_multiply(0.22 * bright));
    }
    painter.circle_filled(c, pitch * 0.7, colour.gamma_multiply(0.5 + 0.5 * bright));
}
