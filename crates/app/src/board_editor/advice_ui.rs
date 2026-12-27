//! The "ノイズと割れの点検" window (AA9, AA12): what the board may get away with, from its shapes alone (`pcb_core::advice`), each
//! finding with why it matters and what to do. Checked again whenever the board changes while the window is open.

use super::*;
use pcb_core::advice::{check, kind_title, Advice, AdviceSettings, Topic};

#[derive(Default)]
pub struct AdviceView {
    pub open: bool,
    pub settings: AdviceSettings,
    /// The tab shown: the cracks, not the noise.
    pub crack: bool,
    /// The finding under the pointer in the list, and the one last gone to (places in the list of all).
    hover: Option<usize>,
    last: Option<usize>,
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
        let (mut open, mut go, mut hover) = (true, None, None);
        let height = (ctx.content_rect().height() - 420.0).clamp(200.0, 560.0);
        egui::Window::new(i18n::tr("ノイズと割れの点検")).id(egui::Id::new("advice_window")).open(&mut open).default_width(480.0).default_pos([(ctx.content_rect().right() - 520.0).max(320.0), 120.0]).show(ctx, |ui| crate::widgets::window_body(ui, |ui| {
            // the two topics side by side with their counts: the cracks used to be under all the noise, out of sight
            const TOPICS: [Topic; 2] = [Topic::Emc, Topic::Crack];
            let names = TOPICS.map(|t| format!("{} ({})", i18n::tr(t.label()), found.iter().filter(|a| a.topic == t).count()));
            let on = self.advice.crack as usize;
            for (k, r) in crate::widgets::segment_bar(ui, &[(&names[0], None), (&names[1], None)], Some(on)).into_iter().enumerate() {
                let tip = ["速い信号の帰り道・コネクタの保護・水晶の下・スイッチングのネットの広さ", "基板の端とネジ穴のそばのセラミックコンデンサ・大きいチップ・重い部品"][k];
                if r.on_hover_text(i18n::tr(tip)).clicked() {
                    self.advice.crack = k == 1;
                }
            }
            let topic = TOPICS[self.advice.crack as usize];
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(i18n::tr("動くけれど、あとで困りやすい所です。発注は止めません")).small());
                crate::icons::help(ui, "ノイズは、速い信号の帰り道・コネクタの保護・水晶の下・スイッチングのネットの広さ。割れは、基板の端とネジ穴のそばのセラミックコンデンサ・大きいチップ・重い部品。速い信号は、ネットクラスの役割と立ち上がり、ネットの名前 (CLK・SCK・SW など)、配線の長さから選びます");
            });
            if topic == Topic::Crack {
                ui.checkbox(&mut self.advice.settings.v_cut, i18n::tr("V カットか、手で割って切り離す")).on_hover_text(i18n::tr("割るときに基板がしなるので、端から 5 mm まで見ます。外すと、削って切り出す基板として 2 mm まで見ます"));
            }
            // (numbered through both topics, as the marks on the board are)
            let list: Vec<(usize, &Advice)> = found.iter().enumerate().filter(|(_, a)| a.topic == topic).collect();
            if list.is_empty() {
                ui.label(egui::RichText::new(i18n::tr("✔ 気になる所は見つかりませんでした")).color(crate::theme::ok()));
                return;
            }
            egui::ScrollArea::vertical().id_salt(("advice_list", topic.key())).max_height(height).min_scrolled_height(height).auto_shrink([false, true]).show(ui, |ui| {
                let mut titles: Vec<&str> = vec![];
                for (_, a) in &list {
                    if !titles.contains(&kind_title(a.kind)) {
                        titles.push(kind_title(a.kind));
                    }
                }
                for title in titles {
                    let of: Vec<&(usize, &Advice)> = list.iter().filter(|(_, a)| kind_title(a.kind) == title).collect();
                    ui.add_space(crate::theme::SPACE_S);
                    // the heading, with why it matters behind the "?"; the way out once under the findings
                    ui.horizontal(|ui| {
                        crate::widgets::heading_inline(ui, title);
                        crate::icons::help(ui, of[0].1.why);
                    });
                    for (k, a) in &of {
                        let row = ui.horizontal_wrapped(|ui| {
                            if ui.add(egui::Button::new(egui::RichText::new(format!("{}", k + 1)).strong().color(Color32::BLACK)).small().fill(crate::theme::warn())).on_hover_text(i18n::tr("その場所へ移ります (基板の上の印と同じ番号です)")).clicked() {
                                go = Some((*k, a.at));
                            }
                            ui.label(i18n::tr_dyn(&a.what));
                        });
                        if row.response.contains_pointer() {
                            hover = Some(*k);
                        }
                    }
                    let mut fixes: Vec<&str> = of.iter().map(|(_, a)| a.fix).collect();
                    fixes.dedup();
                    for f in fixes {
                        ui.label(egui::RichText::new(i18n::trf!("直し方: {}", i18n::tr_dyn(f))).small().color(crate::learn::NOTE));
                    }
                }
            });
        }));
        self.advice.open = open;
        if let Some((k, p)) = go {
            self.advice.last = Some(k);
            self.pan = Vec2::new(p.x as f32, p.y as f32);
            self.zoom = self.zoom.max(25.0);
        }
        self.advice.hover = hover;
    }

    /// While the window is open: a numbered mark at each finding of the topic shown, the one under the pointer in the list (else the
    /// last one gone to) larger.
    pub(super) fn draw_advice(&mut self, painter: &egui::Painter, rect: Rect) {
        if !self.advice.open {
            return;
        }
        let topic = if self.advice.crack { Topic::Crack } else { Topic::Emc };
        let lit = self.advice.hover.or(self.advice.last);
        let marks: Vec<(usize, Point)> = self.advice_now().iter().enumerate().filter(|(_, a)| a.topic == topic).map(|(k, a)| (k, a.at)).collect();
        let font = crate::theme::canvas_font(painter, 13.0);
        for (k, at) in marks {
            let p = self.to_screen(rect, at);
            // (as the marks of the check before ordering: a ring, the number beside it)
            let on = lit == Some(k);
            let r = if on { 16.0 } else { 10.0 };
            painter.circle_stroke(p, r, Stroke::new(if on { 3.0 } else { 2.0 }, crate::theme::warn()));
            let tag = Rect::from_center_size(p + Vec2::new(r + 8.0, -r - 2.0), Vec2::new(18.0, 16.0));
            painter.rect_filled(tag, 3.0, crate::theme::warn());
            painter.text(tag.center(), egui::Align2::CENTER_CENTER, format!("{}", k + 1), font.clone(), Color32::BLACK);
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
        assert!(b.advice_now().iter().all(|a| !kind_title(a.kind).is_empty()), "every kind has its heading");
        // a change of the board is seen
        b.board.parts.retain(|p| p.refdes != "C3");
        b.rev += 1;
        assert!(!kinds(&mut b).contains(&"edge_across"));
    }
}
