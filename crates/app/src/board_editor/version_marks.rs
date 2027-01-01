//! The board's side of "前の版とくらべる" (`version_diff.rs`): the copper, parts and pours that came and went, over the board.

use super::*;
use crate::version_diff::{CAME, CHANGED, GONE};
use pcb_core::diff::Mark;

/// What is marked: the places of the older version that are gone, those of the newer one that came, and the ones to light up (the
/// change under the pointer in the list).
#[derive(Clone, Debug, Default)]
pub struct VersionMarks {
    pub old: Vec<Mark>,
    pub new: Vec<Mark>,
    /// Changed where it is (a value).
    pub same: Vec<Mark>,
    pub lit: Vec<Mark>,
}

impl BoardEditor {
    /// Moves the view to a place, near enough to see it.
    pub fn look_at(&mut self, p: Point) {
        self.pan = Vec2::new(p.x as f32, p.y as f32);
        self.zoom = self.zoom.max(18.0);
    }

    pub(super) fn draw_version_marks(&self, painter: &egui::Painter, rect: Rect) {
        let Some(m) = &self.version_marks else { return };
        let to = |p: Point| self.to_screen(rect, p);
        let draw = |m: &Mark, col: Color32, grow: f32| match m {
            Mark::Track { a, b, width, .. } => {
                let w = (*width as f32 * self.zoom).max(2.0) + grow;
                capsule(painter, to(*a), to(*b), w / 2.0, col.gamma_multiply(0.8), None);
            }
            Mark::Ring { at, diameter } => {
                painter.circle_stroke(to(*at), (*diameter as f32 / 2.0 * self.zoom).max(4.0) + grow, Stroke::new(3.0, col));
            }
            Mark::Outline(pts) => {
                painter.add(egui::Shape::closed_line(pts.iter().map(|p| to(*p)).collect(), Stroke::new(2.0 + grow / 2.0, col)));
            }
        };
        for (list, col, grow) in [(&m.old, GONE, 0.0), (&m.new, CAME, 0.0), (&m.same, CHANGED, 0.0), (&m.lit, Color32::WHITE, 4.0)] {
            list.iter().for_each(|k| draw(k, col, grow));
        }
    }
}
