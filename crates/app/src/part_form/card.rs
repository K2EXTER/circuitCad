//! 「部品の点検」(候補 Q30): everything there is to put right or to look at before the part is saved, in one list at the right of the form:
//! what stops the save, what is only a caution (`PartDef::validate`, the pins that differ from the data sheet, a land not checked),
//! and what is worth a look (ratings left empty, values nobody checked, no model). A click goes to the place.

use super::origin::Field;
use super::pintable::OPEN;
use super::ratings::ITEMS;
use super::{FormTab, PartForm, PartType, SimChoice};
use eframe::egui;
use part_lib::{IssueAt, PartDef};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Level {
    /// The part cannot be saved with it.
    Stop,
    Caution,
    /// The part works without: left empty, or not looked at yet.
    Look,
}

/// Where a click on a line goes.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Go {
    Tab(FormTab),
    Field(Field),
    /// The next value nobody has checked.
    Unchecked,
}

#[derive(Clone, PartialEq, Debug)]
pub(super) struct Line {
    pub level: Level,
    pub text: String,
    pub go: Go,
}

fn tab_of(at: IssueAt) -> FormTab {
    match at {
        IssueAt::Basic => FormTab::Basic,
        IssueAt::Pins => FormTab::Pins,
        IssueAt::Package => FormTab::Package,
        IssueAt::Model => FormTab::Sim,
    }
}

impl PartForm {
    /// The model's terminals no pin was chosen for: "2 (OUT)".
    fn open_terminals(&self) -> Vec<String> {
        if self.sim == SimChoice::None {
            return vec![];
        }
        let roles = super::guess_spice(&self.sim_text).map(|g| g.roles).unwrap_or_default();
        let chosen: Vec<&str> = self.sim_pins.split(|c: char| c.is_whitespace() || c == ',').filter(|s| !s.is_empty()).collect();
        // (a `.model` may leave its last ones out: a transistor's substrate)
        let open = |j: usize| chosen.get(j).map_or(self.sim == SimChoice::Subckt, |p| *p == OPEN);
        roles.iter().enumerate().filter(|(j, _)| open(*j)).map(|(j, r)| format!("{} ({r})", j + 1)).collect()
    }

    /// The lines of the card, in the order they are to be dealt with.
    pub(super) fn card(&self, built: &Result<PartDef, String>) -> Vec<Line> {
        let mut v: Vec<Line> = vec![];
        let mut put = |level: Level, go: Go, text: String| v.push(Line { level, text, go });
        let open = self.open_terminals();
        match built {
            Err(e) => {
                let tab = if self.parse_pins().is_err() {
                    FormTab::Pins
                } else if self.parse_ratings().is_err() {
                    FormTab::Basic
                } else {
                    FormTab::Package
                };
                put(Level::Stop, Go::Tab(tab), e.clone());
            }
            Ok(d) => {
                for i in d.validate() {
                    // the same thing in the file's words, said below with the terminals' names
                    if !open.is_empty() && i.at == IssueAt::Pins && i.message.contains("sim.pins") {
                        continue;
                    }
                    put(if i.error { Level::Stop } else { Level::Caution }, Go::Tab(tab_of(i.at)), i.message);
                }
            }
        }
        if !open.is_empty() {
            put(Level::Stop, Go::Tab(FormTab::Pins), i18n::trf!("モデルの端子 {} に、ピンが選ばれていません。ピン表の「モデルの端子」で選んでください", open.join("・")));
        }
        let differ = self.pin_mismatches();
        if differ > 0 {
            put(Level::Caution, Go::Tab(FormTab::Pins), i18n::trf!("ピン表が、データシートの表と {} か所違います", differ));
        }
        if self.land_unverified {
            put(Level::Caution, Go::Tab(FormTab::Package), i18n::tr("パッドの寸法が概算のままです。データシートの推奨ランドパターンと照らしたら、「概算」の印を外してください").to_string());
        }
        // (a form nothing was typed into yet has everything of this left: the list would only be noise)
        if self.name.trim().is_empty() {
            return v;
        }
        let empty: Vec<&'static str> = ITEMS.iter().map(|i| i.id).filter(|id| self.rt_shows(id) && self.rt_text(id).trim().is_empty()).collect();
        if let Some(first) = empty.first() {
            let names: Vec<&str> = empty.iter().map(|id| i18n::tr(Field::rating(id).label())).collect();
            put(Level::Look, Go::Field(Field::rating(first)), i18n::trf!("定格の空欄: {}。入れると、解析の結果が定格を超えたときに知らせます", names.join("・")));
        }
        let unchecked = self.unchecked();
        if !unchecked.is_empty() {
            let mut names: Vec<&str> = unchecked.iter().take(4).map(|f| i18n::tr(f.label())).collect();
            if unchecked.len() > 4 {
                names.push("…");
            }
            put(Level::Look, Go::Unchecked, i18n::trf!("未確認の値 {} 個: {}", unchecked.len(), names.join("・")));
        }
        if self.sim == SimChoice::None && self.ptype != Some(PartType::Connector) {
            put(Level::Look, Go::Tab(FormTab::Sim), i18n::tr("シミュレーションのモデルがありません。このままでも保存でき、基板には使えます").to_string());
        }
        v
    }

    fn follow(&mut self, go: Go) {
        match go {
            Go::Tab(t) => self.tab = t,
            Go::Field(f) => self.show_field(f),
            Go::Unchecked => self.next_unchecked(),
        }
    }

    /// The card: a heading with the counts, then the lines under their level. The list takes the rest of the column.
    pub(super) fn card_ui(&mut self, ui: &mut egui::Ui, lines: &[Line]) {
        crate::widgets::section_heading(ui, "部品の点検");
        if lines.is_empty() {
            ui.colored_label(crate::theme::ok(), i18n::tr("✔ 問題は見つかりません"));
            return;
        }
        let mut go = None;
        egui::ScrollArea::vertical().id_salt("part_form_issues").auto_shrink([false, false]).show(ui, |ui| {
            // an "error" here only means "cannot be saved yet" (a blank form starts with some), so it is worded as a to-do
            for (level, head, color) in [
                (Level::Stop, "保存の前に直すこと", crate::theme::error()),
                (Level::Caution, "注意", crate::theme::warn()),
                (Level::Look, "できれば確かめること", crate::theme::info()),
            ] {
                let of: Vec<&Line> = lines.iter().filter(|l| l.level == level).collect();
                if of.is_empty() {
                    continue;
                }
                ui.label(egui::RichText::new(i18n::tr(head)).small().strong().color(color));
                for l in of {
                    ui.horizontal_top(|ui| {
                        ui.colored_label(color, "•");
                        let text = egui::RichText::new(i18n::tr_dyn(&l.text)).color(if level == Level::Look { ui.visuals().text_color() } else { color });
                        let r = ui.add(egui::Label::new(text).wrap().sense(egui::Sense::click())).on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(i18n::tr("押すと、直す所を開きます"));
                        if r.hovered() {
                            let y = r.rect.bottom();
                            ui.painter().hline(r.rect.x_range(), y, egui::Stroke::new(1.0, color));
                        }
                        if r.clicked() {
                            go = Some(l.go);
                        }
                    });
                }
            }
        });
        if let Some(g) = go {
            self.follow(g);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::part_form::datasheet_view::Target;

    fn lines(f: &PartForm) -> Vec<Line> {
        f.card(&f.to_def())
    }

    fn find<'a>(v: &'a [Line], text: &str) -> Option<&'a Line> {
        v.iter().find(|l| l.text.contains(text))
    }

    #[test]
    fn a_blank_form_only_says_what_stops_it() {
        let v = lines(&PartForm::for_type("ic"));
        assert!(v.iter().all(|l| l.level != Level::Look), "{v:?}");
        assert_eq!(find(&v, "部品名が空").map(|l| (l.level, l.go)), Some((Level::Stop, Go::Tab(FormTab::Basic))));
    }

    /// One part with something wrong in every tab: each has its line, and its line goes to its tab.
    #[test]
    fn every_kind_of_trouble_has_a_line_and_a_place() {
        let mut f = PartForm::for_type("ic");
        f.name = "X1".into();
        f.land_unverified = true;
        f.rt_t = "150".into();
        f.by_hand(Field::Rating("max_t"));
        f.sim = SimChoice::Subckt;
        f.sim_name = "X1".into();
        f.sim_text = ".subckt X1 in out gnd\nR1 in out 1k\nR2 out gnd 1k\n.ends".into();
        f.sim_pins = format!("1 {OPEN} 2");
        let v = lines(&f);
        for (text, level, go) in [
            ("モデルの端子 2 (", Level::Stop, Go::Tab(FormTab::Pins)),
            ("概算", Level::Caution, Go::Tab(FormTab::Package)),
            ("定格の空欄", Level::Look, Go::Field(Field::Of(Target::MaxV))),
            ("未確認の値", Level::Look, Go::Unchecked),
        ] {
            assert_eq!(find(&v, text).map(|l| (l.level, l.go)), Some((level, go)), "{text}: {v:?}");
        }
        assert!(find(&v, "sim.pins").is_none(), "said once, in the form's words: {v:?}");
        // the terminal chosen, the rest dealt with: nothing is left
        f.sim_pins = "1 3 2".into();
        f.land_unverified = false;
        (f.rt_v, f.rt_i, f.rt_p) = ("40".into(), "1".into(), "0.5".into());
        for id in ["derate", "theta_jc", "theta_ja"] {
            f.rt_remove(id);
        }
        f.all_origins(super::super::origin::Origin::Hand);
        assert_eq!(lines(&f), vec![]);
    }

    #[test]
    fn a_line_that_cannot_be_read_goes_to_its_tab() {
        let mut f = PartForm { name: "X".into(), pins_text: "1 A sideways\n2 B".into(), ..Default::default() };
        assert_eq!(lines(&f)[0].go, Go::Tab(FormTab::Pins));
        f.pins_text = "1 A\n2 B".into();
        f.rt_v = "forty".into();
        assert_eq!(lines(&f)[0].go, Go::Tab(FormTab::Basic));
    }

    #[test]
    fn a_click_opens_the_empty_rating() {
        let mut f = PartForm { name: "X".into(), tab: FormTab::Package, ..Default::default() };
        let go = find(&lines(&f), "定格の空欄").unwrap().go;
        f.follow(go);
        assert_eq!((f.tab, f.origin_at), (FormTab::Basic, Some(Field::Of(Target::MaxV))));
    }
}
