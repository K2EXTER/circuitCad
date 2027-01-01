//! The schematic's side of "前の版とくらべる" (`version_diff.rs`): the parts and wires that came and went, on their sheet.

use super::*;
use crate::version_diff::{CAME, CHANGED, GONE};
use sch_core::diff::Mark;

/// The places of the older version, of the newer one, and the ones to light up (the change under the pointer in the list), each with
/// its sheet.
#[derive(Clone, Debug, Default)]
pub struct VersionMarks {
    pub old: Vec<(usize, Mark)>,
    pub new: Vec<(usize, Mark)>,
    /// Changed where it is (a value).
    pub same: Vec<(usize, Mark)>,
    pub lit: Vec<(usize, Mark)>,
}

impl SchEditor {
    /// Opens the sheet of a mark (the last one there is, when the sheet is only in the older version) and moves the view to it.
    pub fn look_at(&mut self, (sheet, m): (usize, Mark)) {
        self.go_to_sheet(sheet.min(self.sch.sheet_count() - 1));
        let (Mark::Line(a, b) | Mark::Box(a, b)) = m;
        self.pan = Vec2::new((a.0 + b.0) as f32 / 2.0, (a.1 + b.1) as f32 / 2.0);
    }

    pub(super) fn draw_version_marks(&self, painter: &egui::Painter, rect: Rect) {
        let Some(m) = &self.version_marks else { return };
        let to = |p: Pt| self.to_screen(rect, (p.0 as f32, p.1 as f32));
        let on = self.sch.active_sheet;
        let draw = |m: &Mark, col: Color32, w: f32| match m {
            Mark::Line(a, b) => {
                painter.line_segment([to(*a), to(*b)], Stroke::new(w + 2.0, col.gamma_multiply(0.7)));
            }
            Mark::Box(a, b) => {
                let r = Rect::from_two_pos(to(*a), to(*b));
                painter.rect(r, 4.0, col.gamma_multiply(0.12), Stroke::new(w, col), egui::StrokeKind::Outside);
            }
        };
        for (list, col, w) in [(&m.old, GONE, 2.0), (&m.new, CAME, 2.0), (&m.same, CHANGED, 2.0), (&m.lit, Color32::WHITE, 3.5)] {
            list.iter().filter(|(k, _)| *k == on).for_each(|(_, m)| draw(m, col, w));
        }
    }
}
