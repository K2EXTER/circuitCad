//! "使う人の誤り" (candidate V14): the supply reversed, a supply too high, an output shorted at its connector, each checked against the
//! part ratings (`sim_core::misuse`). The usual mistakes of the sheet are listed with a box each; the button checks those ticked, on
//! another thread (`run_job`).

use super::*;
use sim_core::misuse::{check_misuse, usual_misuses, Misuse, MisuseReport, MisuseSettings};

/// The section's mistakes (ticked or not), the voltage of "too high", and the last answer.
#[derive(Default)]
pub(crate) struct MisuseUi {
    /// The usual mistakes of the sheet as last listed, with their boxes.
    pub(super) list: Vec<(Misuse, bool)>,
    /// The voltage typed for "too high" (blank: the next common voltage).
    pub(super) over: String,
    pub(super) view: Option<Result<Vec<MisuseReport>, String>>,
}

impl SchEditor {
    /// The usual mistakes of the sheet, keeping the boxes of those listed before.
    fn misuse_list(&mut self) {
        let Ok(c) = self.sim_circuit() else { return };
        let over = parse_value(&self.misuse.over).filter(|v| *v > 0.0);
        let fresh: Vec<Misuse> = usual_misuses(&self.sch, &c)
            .into_iter()
            .map(|m| match (m, over) {
                (Misuse::Over(s, _), Some(v)) => Misuse::Over(s, v),
                (m, _) => m,
            })
            .collect();
        let old = std::mem::take(&mut self.misuse.list);
        self.misuse.list = fresh.into_iter().map(|m| {
            let on = old.iter().find(|(o, _)| std::mem::discriminant(o) == std::mem::discriminant(&m) && o.title().split(' ').next() == m.title().split(' ').next()).is_none_or(|(_, on)| *on);
            (m, on)
        }).collect();
    }

    /// Checks the ticked mistakes: at once (the command line, the tests) or on another thread (the button).
    pub fn run_misuse(&mut self) {
        self.misuse_job(false);
    }

    /// `run_misuse` on another thread, as the button does (command line `--misuse --bg`).
    pub fn start_misuse(&mut self) {
        self.misuse_job(true);
    }

    fn misuse_job(&mut self, background: bool) {
        self.misuse_list();
        let list: Vec<Misuse> = self.misuse.list.iter().filter(|(_, on)| *on).map(|(m, _)| m.clone()).collect();
        let circuit = self.sim_circuit().map_err(|e| e.join(" / "));
        let sch = self.sch.clone();
        let compute = move || -> Result<Vec<MisuseReport>, String> {
            let c = circuit?;
            if list.is_empty() {
                return Err("試す誤りがありません。電源 (− が GND の直流の電圧源) か、コネクタ (J・P・CN の部品かピンヘッダ) につながった線が要ります".into());
            }
            list.iter().map(|m| check_misuse(&sch, &c, m, &MisuseSettings::default())).collect()
        };
        self.run_job(background, "使う人の誤り", compute, |s, result| {
            s.status = match &result {
                Ok(v) => {
                    let bad = v.iter().filter(|r| r.level != sim_core::Danger::Safe).count();
                    if bad == 0 { format!("使う人の誤り: {} 件とも安全です", v.len()) } else { format!("使う人の誤り: {} 件のうち {bad} 件で部品が危ない", v.len()) }
                }
                Err(e) => format!("使う人の誤りを試せませんでした: {e}"),
            };
            s.misuse.view = Some(result);
            s.mark_made("misuse");
        });
    }

    pub(super) fn panel_misuse(&mut self, ui: &mut egui::Ui) {
        if self.misuse.list.is_empty() {
            self.misuse_list();
        }
        if self.misuse.list.is_empty() {
            ui.label(egui::RichText::new(i18n::tr("試す誤りがありません。電源 (− が GND の直流の電圧源) か、コネクタ (J・P・CN の部品かピンヘッダ) につながった線があると、逆につなぐ・高すぎる電源・ショートを試せます")).small());
            return;
        }
        for (m, on) in self.misuse.list.iter_mut() {
            let tip = match m {
                Misuse::Reverse(_) => i18n::tr("電源の + と − を逆につないだとき。電池の向きの間違い・センタープラスとマイナスの AC アダプタの取り違えで起きます"),
                Misuse::Over(..) => i18n::tr("決めた電圧より高い電源をつないだとき。5V の回路に 9V・12V の AC アダプタをつなぐ間違いです。電圧は下の欄で変えられます"),
                Misuse::Short(_) => i18n::tr("コネクタに出る線を GND にショートしたとき (0.01 Ω)。ケーブルの差し間違い・ドライバーで触った・つないだ先の故障で起きます"),
            };
            ui.checkbox(on, i18n::tr_dyn(&m.title())).on_hover_text(tip);
        }
        ui.horizontal(|ui| {
            ui.label(i18n::tr("高すぎる電源"));
            let r = ui.add(egui::TextEdit::singleline(&mut self.misuse.over).desired_width(44.0).hint_text(i18n::tr("自動"))).on_hover_text(i18n::tr("試す電圧 (V)。空欄なら、いまの電圧の次によく使う電圧 (3.3 → 5 → 9 → 12 → 15 → 24 V)"));
            ui.label("V");
            if r.lost_focus() {
                self.misuse_list();
            }
        });
        if ui.button(i18n::tr("誤りを入れて、部品が無事か見る")).on_hover_text(i18n::tr("印を付けた誤りを 1 つずつ回路に入れて DC 動作点を解き、正しい回路のときには無かった定格の超え (電圧・電流・電力、IC の電源ピンの最大電圧と逆電圧) を探します。ヒューズがある回路は、電源を入れてから 1 秒の過渡解析で切れるかも見て、切れたあとの状態で確かめます")).clicked() {
            self.start_misuse();
        }
        let Some(view) = &self.misuse.view else { return };
        let list = match view {
            Ok(v) => v,
            Err(e) => {
                ui.colored_label(crate::theme::error(), i18n::tr_dyn(e));
                return;
            }
        };
        for r in list {
            ui.separator();
            let color = match r.level {
                sim_core::Danger::Safe => crate::theme::ok(),
                sim_core::Danger::Caution => crate::theme::warn(),
                sim_core::Danger::Danger => crate::theme::error(),
            };
            ui.label(egui::RichText::new(i18n::tr_dyn(&r.misuse.title())).strong().color(color));
            for line in r.summary() {
                ui.label(egui::RichText::new(i18n::tr_dyn(&line)).small());
            }
            for a in &r.advice {
                ui.label(egui::RichText::new(i18n::trf!("・{}", i18n::tr_dyn(a))).small().color(crate::learn::NOTE));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sample_lists_its_mistakes_and_they_are_safe() {
        let mut e = SchEditor::default();
        e.load_path(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples/misuse_protection.schjson"));
        e.run_misuse();
        assert_eq!(e.misuse.list.len(), 3);
        let v = e.misuse.view.as_ref().unwrap().as_ref().unwrap();
        assert!(v.iter().all(|r| r.level == sim_core::Danger::Safe), "{:?}", v.iter().map(|r| r.summary()).collect::<Vec<_>>());
        // a typed voltage replaces the automatic one, the boxes are kept
        e.misuse.list[2].1 = false;
        e.misuse.over = "24".into();
        e.run_misuse();
        assert_eq!(e.misuse.list[1].0, Misuse::Over("V1".into(), 24.0));
        assert!(!e.misuse.list[2].1);
        assert_eq!(e.misuse.view.as_ref().unwrap().as_ref().unwrap().len(), 2);
    }
}
