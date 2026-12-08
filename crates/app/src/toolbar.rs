//! The toolbar on the menu line (`docs/ui-comparison.md` 7.): the operations on the whole drawing (save, undo, redo, fit)
//! and, at the right end, the tab's check (the schematic's ▶ 計算, F5). The drawing tools stay in the left panel: the top
//! is for what acts on the whole drawing, the panel for what is placed and changed.
//!
//! Only pictures every program draws the same are shown alone (save, undo, redo); the others carry their word.

use super::*;
use crate::actions::{self, Act};
use crate::icons::{self, Icon};

impl App {
    /// The toolbar, after the menus on the same line. On the prototype and bench tabs (their own undo is in their panels)
    /// it shows nothing for now.
    pub(super) fn top_toolbar(&mut self, ui: &mut egui::Ui) {
        let on_sch = self.mode == Mode::Schematic;
        if !on_sch && self.mode != Mode::Board {
            return;
        }
        ui.separator();
        let (can_undo, can_redo) = if on_sch { self.sch.can_undo_redo() } else { self.board_ed.can_undo_redo() };
        if icons::icon_square(ui, Icon::Save, "保存", true, &tip(Act::Save, None)).clicked() {
            self.run_act(Act::Save);
        }
        if icons::icon_square(ui, Icon::Undo, "元に戻す", can_undo, &tip(Act::Undo, (!can_undo).then_some("取り消す操作がありません"))).clicked() {
            self.run_act(Act::Undo);
        }
        if icons::icon_square(ui, Icon::Redo, "やり直し", can_redo, &tip(Act::Redo, (!can_redo).then_some("やり直す操作がありません"))).clicked() {
            self.run_act(Act::Redo);
        }
        if ui.button(i18n::tr("全体")).on_hover_text(tip(Act::Fit, None)).clicked() {
            self.run_act(Act::Fit);
        }
        if on_sch {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                // the run mark in green, as the play buttons of other programs; the word stays in the text colour
                let label = (
                    egui::RichText::new("▶").color(crate::theme::OK),
                    i18n::trf!("計算 ({})", i18n::tr(self.sch.last_run_name())),
                );
                let why = self.sch.why_not(Act::Rerun);
                // the app's own button look: the menu line draws its buttons as bare text, and the tab's check must read as a
                // button, not a menu
                ui.set_style(ui.ctx().style_of(ui.ctx().theme()));
                let r = crate::widgets::unless(ui, why, egui::Button::new(label));
                if r.on_hover_text(i18n::tr("最後に動かした解析を、いまの回路で計算します (初めは DC 動作点)。ほかの解析は、左のパネルの「解析」のタブから選びます\nショートカット: F5")).clicked() {
                    self.run_act(Act::Rerun);
                }
            });
        }
    }
}

/// A button's hover: what the operation does and its key (from the one table of operations), and why it cannot be used now.
fn tip(act: Act, why_not: Option<&str>) -> String {
    let x = actions::action(act);
    let mut s = i18n::trf!("{}\nショートカット: {}", i18n::tr(x.desc), x.key);
    if let Some(w) = why_not {
        s.push('\n');
        s.push_str(&i18n::trf!("使えない: {}", i18n::tr(w)));
    }
    s
}
