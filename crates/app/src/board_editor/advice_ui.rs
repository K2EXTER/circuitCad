//! The "ノイズと割れの点検" window (AA9, AA12): what the board may get away with, from its shapes alone (`pcb_core::advice`), each
//! finding with why it matters and what to do. Checked again whenever the board changes while the window is open.

use super::*;
use pcb_core::advice::{check, Advice, AdviceSettings, Topic};

#[derive(Default)]
pub struct AdviceView {
    pub open: bool,
    pub settings: AdviceSettings,
    /// The findings, for this revision of the board and these settings.
    found: Option<(u64, AdviceSettings, Vec<Advice>)>,
}

impl BoardEditor {
    pub fn open_advice(&mut self) {
        self.advice.open = true;
    }

    /// The findings of the board as it is now.
    pub(super) fn advice_now(&mut self) -> &[Advice] {
        let (rev, s) = (self.rev, self.advice.settings);
        if self.advice.found.as_ref().is_none_or(|(r, x, _)| *r != rev || *x != s) {
            self.advice.found = Some((rev, s, check(&self.board, &s)));
        }
        self.advice.found.as_ref().map_or(&[], |f| &f.2)
    }

    pub fn advice_window(&mut self, ctx: &egui::Context) {
        if !self.advice.open {
            return;
        }
        let found = self.advice_now().to_vec();
        let (mut open, mut go) = (true, None);
        egui::Window::new(i18n::tr("ノイズと割れの点検")).id(egui::Id::new("advice_window")).open(&mut open).default_width(480.0).default_pos([(ctx.content_rect().right() - 520.0).max(320.0), 120.0]).show(ctx, |ui| crate::widgets::window_body(ui, |ui| {
            ui.label(egui::RichText::new(i18n::tr("動くけれど、あとで困りやすい所を、基板の形だけから探します。DRC の違反ではないので、発注は止めません。")).small()).on_hover_text(i18n::tr("ノイズは、速い信号の帰り道・コネクタの保護・水晶の下・スイッチングのネットの広さ。割れは、基板の端とネジ穴のそばのセラミックコンデンサ・大きいチップ・重い部品。速い信号は、ネットクラスの役割と立ち上がり、ネットの名前 (CLK・SCK・SW など)、配線の長さから選びます"));
            ui.checkbox(&mut self.advice.settings.v_cut, i18n::tr("V カットか、手で割って切り離す")).on_hover_text(i18n::tr("割るときに基板がしなるので、端から 5 mm まで見ます。外すと、削って切り出す基板として 2 mm まで見ます"));
            if found.is_empty() {
                ui.label(egui::RichText::new(i18n::tr("気になる所は見つかりませんでした")).color(crate::theme::ok()));
            }
            egui::ScrollArea::vertical().max_height(420.0).show(ui, |ui| {
                for topic in [Topic::Emc, Topic::Crack] {
                    let list: Vec<&Advice> = found.iter().filter(|a| a.topic == topic).collect();
                    if list.is_empty() {
                        continue;
                    }
                    ui.label(egui::RichText::new(format!("{} ({})", i18n::tr(topic.label()), list.len())).strong());
                    // the reason once for each kind, under its findings
                    let mut kinds: Vec<&str> = list.iter().map(|a| a.kind).collect();
                    kinds.dedup();
                    for kind in kinds {
                        let of: Vec<&&Advice> = list.iter().filter(|a| a.kind == kind).collect();
                        for a in &of {
                            ui.horizontal_wrapped(|ui| {
                                if ui.small_button(i18n::tr("見る")).on_hover_text(i18n::tr("その場所へ移ります")).clicked() {
                                    go = Some(a.at);
                                }
                                ui.label(i18n::tr_dyn(&a.what));
                            });
                        }
                        ui.label(egui::RichText::new(i18n::trf!("なぜ: {}", i18n::tr_dyn(of[0].why))).small().weak());
                        ui.label(egui::RichText::new(i18n::trf!("直し方: {}", i18n::tr_dyn(of[0].fix))).small().color(crate::learn::NOTE));
                        ui.add_space(6.0);
                    }
                }
            });
        }));
        self.advice.open = open;
        if let Some(p) = go {
            self.pan = Vec2::new(p.x as f32, p.y as f32);
            self.zoom = self.zoom.max(25.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_window_follows_the_board_and_its_switch() {
        let p = crate::project::load(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples/board_advice.ccproj")).unwrap();
        let mut b = BoardEditor { board: p.board.clone(), ..Default::default() };
        b.open_advice();
        let ctx = egui::Context::default();
        let mut out = ctx.run_ui(Default::default(), |ui| b.advice_window(ui.ctx()));
        out.textures_delta.clear();
        let kinds = |b: &mut BoardEditor| b.advice_now().iter().map(|a| a.kind).collect::<Vec<_>>();
        let all = kinds(&mut b);
        for k in ["via_return", "slit", "crystal", "protection", "near_screw", "edge_across", "large_chip", "heavy"] {
            assert!(all.contains(&k), "{k} in {all:?}");
        }
        // a change of the board is seen
        b.board.parts.retain(|p| p.refdes != "C3");
        b.rev += 1;
        assert!(!kinds(&mut b).contains(&"edge_across"));
    }
}
