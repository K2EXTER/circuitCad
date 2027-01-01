//! Accepting a finding ("承知する"): the small window that asks for the reason, and the list of what was accepted. The DRC's list, the
//! check before ordering and the marks on the board leave accepted findings out (`pcb_core::drc::split_accepted`).

use super::*;
use pcb_core::drc::{accept, can_accept, split_accepted, Violation};

/// What the lists ask for: go to the place of a finding, or accept it.
#[derive(Default)]
pub(super) struct FindingAsk {
    pub go: Option<Point>,
    pub accept: Option<Violation>,
}

/// The finding the window asks about, with the reason typed so far.
pub(super) struct Accepting {
    finding: Violation,
    note: String,
}

/// One finding of a list: its text (a click goes there) and the button to accept it.
pub(super) fn finding_row(ui: &mut egui::Ui, x: &Violation, ask: &mut FindingAsk) {
    ui.horizontal_wrapped(|ui| {
        if ui.link(format!("({:.1}, {:.1}) {}", x.at.x, x.at.y, i18n::tr_dyn(&x.message))).on_hover_text(i18n::tr("その場所へ移ります")).clicked() {
            ask.go = Some(x.at);
        }
        if can_accept(x)
            && ui.small_button(i18n::tr("承知する…")).on_hover_text(i18n::tr("直さずにこのままにする理由があるときに、理由を書いて、この指摘を一覧と件数から外します。部品や配線が動いて指摘の内容か場所が変わると、また出ます。「③ 確認する」の「承知した指摘」から、いつでも戻せます")).clicked()
        {
            ask.accept = Some(x.clone());
        }
    });
}

impl BoardEditor {
    pub(super) fn answer_finding(&mut self, ask: FindingAsk) {
        if let Some(at) = ask.go {
            self.go_to(at);
        }
        if let Some(finding) = ask.accept {
            self.accepting = Some(Accepting { finding, note: String::new() });
        }
    }

    fn go_to(&mut self, at: Point) {
        self.pan = Vec2::new(at.x as f32, at.y as f32);
        self.zoom = self.zoom.max(25.0);
    }

    /// Opens the window for the first finding the DRC list shows (`--drc-accept`).
    pub(crate) fn ask_accept_first(&mut self) {
        self.accepting = self.violations.iter().find(|x| can_accept(x)).map(|x| Accepting { finding: x.clone(), note: String::new() });
    }

    /// Take `x` out of the lists for the reason `note`, as one step of undo.
    pub fn accept_finding(&mut self, x: &Violation, note: &str) {
        // (the board's copper stays as it was checked)
        let ran = self.drc_ran;
        self.checkpoint();
        self.drc_ran = ran;
        accept(&mut self.board, x, note);
        let (open, _) = split_accepted(&self.board, std::mem::take(&mut self.violations));
        self.violations = open;
        self.recheck_order();
        self.status = i18n::tr("指摘を承知しました。「③ 確認する」の「承知した指摘」で、理由を見たり、戻したりできます").to_string();
    }

    /// Put the accepted finding `k` back among the open ones.
    pub fn take_back_accepted(&mut self, k: usize) {
        if k >= self.board.accepted.len() {
            return;
        }
        let ran = self.drc_ran;
        self.checkpoint();
        self.drc_ran = ran;
        self.board.accepted.remove(k);
        if ran {
            self.run_drc();
        }
        self.recheck_order();
        self.status = i18n::tr("承知をやめました。まだ当てはまる指摘は、また一覧に出ます").to_string();
    }

    /// The check before ordering again, with the same row left open.
    fn recheck_order(&mut self) {
        if !self.order.open || !self.order.ran {
            return;
        }
        let words = |t: &str| t.chars().filter(|c| !c.is_ascii_digit()).collect::<String>();
        let shown = self.order.shown.and_then(|i| self.order.checks.get(i)).map(|c| words(&c.title));
        self.run_checks();
        if let Some(i) = self.order.checks.iter().position(|c| Some(words(&c.title)) == shown) {
            self.order.shown = Some(i);
        }
    }

    /// The accepted findings under the DRC's list.
    pub(super) fn accepted_list(&mut self, ui: &mut egui::Ui) {
        if self.board.accepted.is_empty() {
            return;
        }
        let (mut back, mut go) = (None, None);
        egui::CollapsingHeader::new(i18n::trf!("承知した指摘 ({})", self.board.accepted.len())).id_salt("accepted_findings").show(ui, |ui| {
            for (k, a) in self.board.accepted.iter().enumerate() {
                if ui.link(format!("({:.1}, {:.1}) {}", a.at.x, a.at.y, i18n::tr_dyn(&a.message))).on_hover_text(i18n::tr("その場所へ移ります")).clicked() {
                    go = Some(a.at);
                }
                ui.horizontal_wrapped(|ui| {
                    ui.label(i18n::trf!("理由: {}", a.note));
                    if ui.small_button(i18n::tr("承知をやめる")).on_hover_text(i18n::tr("この指摘を、また一覧と件数に戻します")).clicked() {
                        back = Some(k);
                    }
                });
            }
        });
        if let Some(at) = go {
            self.go_to(at);
        }
        if let Some(k) = back {
            self.take_back_accepted(k);
        }
    }

    /// The window that asks why the finding may stay.
    pub fn accept_window(&mut self, ctx: &egui::Context) {
        let Some(mut a) = self.accepting.take() else { return };
        let (mut open, mut done, mut cancel) = (true, false, false);
        egui::Window::new(i18n::tr("指摘を承知する")).id(egui::Id::new("accept_window")).open(&mut open).collapsible(false).resizable(false).default_width(420.0).default_pos(crate::widgets::beside_panel()).show(ctx, |ui| crate::widgets::window_body(ui, |ui| {
            ui.label(i18n::tr_dyn(&a.finding.message));
            ui.add_space(crate::theme::SPACE_S);
            ui.label(i18n::tr("このままでよい理由"));
            ui.add(egui::TextEdit::singleline(&mut a.note).hint_text(i18n::tr("例: 試作なので手はんだで付ける")).desired_width(f32::INFINITY)).on_hover_text(i18n::tr("あとで見た人 (自分も) が、なぜ直さなかったか分かるように書きます。基板のファイルに残ります"));
            ui.horizontal(|ui| {
                let empty = a.note.trim().is_empty();
                done = crate::widgets::primary_button(ui, empty.then_some("理由を書くと押せます"), "承知する").on_hover_text(i18n::tr("この指摘を一覧と件数から外します")).clicked();
                cancel = ui.button(i18n::tr("やめる")).on_hover_text(i18n::tr("何も変えずに閉じます")).clicked();
            });
        }));
        if done {
            self.accept_finding(&a.finding, &a.note);
        } else if open && !cancel {
            self.accepting = Some(a);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_accepted_finding_leaves_every_list_and_comes_back() {
        let mut e = BoardEditor { board: pcb_core::Board::new("t", 30.0, 20.0), ..Default::default() };
        for x in [10.0, 10.5] {
            e.board.vias.push(pcb_core::Via { pos: Point::new(x, 10.0), diameter: 0.6, drill: 0.3, net: "A".into() });
        }
        e.run_drc();
        let near = e.violations.iter().find(|v| v.message.contains("ビアの穴どうし")).expect("the two vias are too near").clone();
        let n = e.violations.len();
        e.open_order();
        let blocked = |e: &BoardEditor| e.order.checks.iter().any(|c| c.title.starts_with("DRC 違反"));
        assert!(blocked(&e));
        e.accept_finding(&near, "試作なので");
        assert_eq!((e.violations.len(), e.board.accepted.len()), (n - 1, 1));
        assert!(!blocked(&e) && e.order.checks.iter().any(|c| c.title.starts_with("承知した指摘")));
        e.settle_live_drc();
        assert!(e.live_findings().is_empty(), "no mark on the board either");
        e.take_back_accepted(0);
        assert!(e.violations.len() == n && blocked(&e));
        e.settle_live_drc();
        assert_eq!(e.live_findings().len(), 1);
        // the undo step brings the acceptance back
        e.undo();
        assert_eq!(e.board.accepted.len(), 1);
    }
}
