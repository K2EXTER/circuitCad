//! The toolbar on the menu line (`docs/ui-comparison.md` 7.): the operations on the whole drawing (save, undo, redo, fit)
//! and, at the right end, the tab's check (the schematic's ▶ 計算, F5). The drawing tools stay in the left panel: the top
//! is for what acts on the whole drawing, the panel for what is placed and changed.
//!
//! Only pictures every program draws the same are shown alone (save, undo, redo); the others carry their word.

use super::*;
use crate::actions::{self, Act};
use crate::icons::{self, Icon};

impl App {
    /// The toolbar, after the menus on the same line, the same on every tab: save, undo and redo in one place. The proto and
    /// bench tabs save the schematic's file (their layouts and readings are kept in it); the proto tab undoes the stripboard's
    /// and perfboard's edits (the breadboard keeps no history), the bench tab has nothing to undo.
    pub(super) fn top_toolbar(&mut self, ui: &mut egui::Ui) {
        let on_sch = self.mode == Mode::Schematic;
        ui.separator();
        let (can, none_why) = match self.mode {
            Mode::Schematic => (self.sch.can_undo_redo(), None),
            Mode::Board => (self.board_ed.can_undo_redo(), None),
            Mode::Proto => match self.breadboard.proto_can_undo_redo(&self.sch) {
                Ok(c) => (c, None),
                Err(why) => ((false, false), Some(why)),
            },
            Mode::Bench => ((false, false), Some("実機のタブには、取り消す操作がありません (測った値は回路図の仕様の表に入ります)")),
        };
        let (can_undo, can_redo) = can;
        let mut save_tip = format!("{}\n{}", tip(Act::Save, None), i18n::trf!("保存先: {}", self.save_target()));
        if matches!(self.mode, Mode::Proto | Mode::Bench) {
            save_tip = format!("{save_tip}\n{}", i18n::tr("このタブの並べ方・測った値は、回路図のファイルに入ります"));
        }
        if icons::icon_square(ui, Icon::Save, "保存", true, &save_tip).clicked() {
            self.run_act(Act::Save);
        }
        if icons::icon_square(ui, Icon::Undo, "元に戻す", can_undo, &tip(Act::Undo, (!can_undo).then_some(none_why.unwrap_or("取り消す操作がありません")))).clicked() {
            self.run_act(Act::Undo);
        }
        if icons::icon_square(ui, Icon::Redo, "やり直し", can_redo, &tip(Act::Redo, (!can_redo).then_some(none_why.unwrap_or("やり直す操作がありません")))).clicked() {
            self.run_act(Act::Redo);
        }
        // the whole picture: the bench tab's board fits itself
        if self.mode != Mode::Bench && ui.button(i18n::tr("全体")).on_hover_text(tip(Act::Fit, None)).clicked() {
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
