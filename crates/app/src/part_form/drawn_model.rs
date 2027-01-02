//! The part form's side of 「等価回路を描く」 (候補 Q32; the drawing desk is `schematic/model_desk.rs`): the pins as the model's terminals,
//! the data sheet's figures by a short name, and the finished model put into the simulation tab.

use super::{FormRequest, FormTab, PartForm, SimChoice};
use eframe::egui;
use sch_core::model_sheet::{Made, ModelSheet, Terminal};
use sch_core::PinSide;

/// The short name of a row of the ratings: its last word in Latin letters ("順方向電圧 Vf" → VF, "オン抵抗 RDS(on)" → RDSON).
fn short_name(row: &str) -> Option<String> {
    row.split(|c: char| c.is_whitespace() || !c.is_ascii())
        .map(|w| w.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '_').collect::<String>())
        .filter(|w| w.starts_with(|c: char| c.is_ascii_alphabetic()))
        .next_back()
        .map(|w| w.to_ascii_uppercase())
}

/// The number a cell starts with ("0.9V", "50 mΩ", "1.2〜1.8 V" → 1.2).
fn first_number(cell: &str) -> Option<f64> {
    let t = cell.trim().trim_start_matches(['±', '~', '<', '>', '=', ' ']);
    let end = t.find(|c: char| !(c.is_ascii_digit() || matches!(c, '.' | '-' | '+'))).unwrap_or(t.len());
    let number: f64 = t[..end].parse().ok()?;
    let unit = t[end..].trim_start();
    // the prefix only before a unit: "50 mΩ" is milli, "5 m" (a length) and "85 %" are not scaled
    let mut c = unit.chars();
    let scale = match (c.next(), c.next()) {
        (Some('m'), Some(u)) if u.is_alphabetic() || u == 'Ω' => 1e-3,
        (Some('u' | 'µ' | 'μ'), Some(_)) => 1e-6,
        (Some('n'), Some(_)) => 1e-9,
        (Some('p'), Some(_)) => 1e-12,
        (Some('k' | 'K'), _) => 1e3,
        (Some('M'), Some(_)) => 1e6,
        _ => 1.0,
    };
    Some(number * scale)
}

impl PartForm {
    /// The pins the model has a terminal for (not the ones that are not connected), with their side of the symbol; of unit A for a
    /// model of one unit.
    pub fn model_terminals(&self, unit: bool) -> Result<Vec<(Terminal, PinSide)>, String> {
        let v = part_lib::model_terminals(&self.parse_pins()?, unit);
        if v.is_empty() {
            return Err(i18n::tr("ピン表にピンがありません。先に「③ ピン」でピンを入れてください").to_string());
        }
        Ok(v)
    }

    /// The model in the boxes of the tab as a drawing; Err: what of it has no place in one.
    pub fn model_as_drawing(&self) -> Result<ModelSheet, Vec<String>> {
        let mut def = self.to_def().map_err(|e| vec![e])?;
        def.model_sheet = None;
        def.model_drawing()
    }

    /// Why the model could not be drawn, said beside the button (under the boxes a long model puts it out of sight).
    pub fn refuse_drawing(&mut self, why: String) {
        self.tab = FormTab::Sim;
        self.draw_refused = Some(why);
    }

    /// The figures of the data sheet a drawing may name in braces: (name, value, what it is).
    pub fn data_values(&self) -> Vec<(String, f64, String)> {
        let mut v: Vec<(String, f64, String)> = vec![];
        let mut put = |k: String, x: Option<f64>, what: String| {
            if let Some(x) = x.filter(|_| !v.iter().any(|e| e.0 == k)) {
                v.push((k, x, what));
            }
        };
        for (k, text, what) in [("VMAX", &self.rt_v, "最大電圧"), ("IMAX", &self.rt_i, "最大電流"), ("PMAX", &self.rt_p, "最大電力")] {
            put(k.into(), sim_core::parse_value(text), i18n::tr(what).to_string());
        }
        for [name, value, condition] in super::ratings::split_rows(&self.rt_rows) {
            if let Some(k) = short_name(&name) {
                put(k, first_number(&value), format!("{} {} {}", name.trim(), value.trim(), condition.trim()).trim().to_string());
            }
        }
        v
    }

    /// The model made on the desk, in the boxes of the simulation tab, read once by the simulator. `units`: each unit's pins, for a
    /// model of one unit.
    pub fn take_drawn_model(&mut self, m: Made, units: Vec<Vec<String>>) {
        let name = m.text.lines().find_map(|l| l.strip_prefix(".subckt ")).and_then(|l| l.split_whitespace().next()).unwrap_or("MODEL1").to_string();
        self.draw_refused = None;
        self.sim = SimChoice::Subckt;
        self.sim_element.clear();
        self.sim_name = name;
        self.sim_pins = m.pins.join(" ");
        let several = units.len();
        self.sim_units = units;
        // (what was written there was about the model before)
        self.sim_limits = i18n::tr("自分で描いた等価回路のモデルです。図に入れた働きだけを表し、入れていないもの (温度・ばらつき・容量・電流の限界など) は計算に出ません").to_string();
        let source = i18n::tr("自分で描いた等価回路").to_string();
        // (a maker's model in the drawing makes the whole a maker's: it may not be passed on)
        let kind = if m.vendor { sch_core::OriginKind::Vendor } else { sch_core::OriginKind::Equivalent };
        self.sim_origin = Some((sch_core::ModelOrigin { kind, source }, m.text.clone()));
        self.sim_text = m.text;
        self.tab = FormTab::Sim;
        self.trial_message = Some(self.trial_read());
        let mut said = vec![i18n::tr("描いた等価回路をモデルにしました。下の「試す回路…」で動きを確かめられます").to_string()];
        if !m.used.is_empty() {
            said.push(i18n::trf!("使った値: {}", m.used.iter().map(|(k, v)| format!("{k} = {}", sim_core::format_value(*v))).collect::<Vec<_>>().join("・")));
        }
        if several > 1 {
            said.push(i18n::trf!("1 ユニットぶんのモデルを、{several} ユニットに 1 つずつ入れます。下の「ユニットごとの端子」をピン表と見比べてください"));
        }
        said.extend(m.notes);
        if m.vendor {
            said.push(i18n::tr("メーカーのモデルを使った部品が図に入っているので、この部品をほかの人に渡すときは、メーカーの条件を確かめてください").to_string());
        }
        self.spice_message = Some(Ok(said.join("\n")));
    }

    /// The button that opens the desk, at the top of the simulation tab.
    pub(super) fn drawn_model_ui(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            let why = self.model_terminals(false).is_err().then_some("ピン表にピンがありません。先に「③ ピン」でピンを入れます");
            let label = if self.model_sheet.is_some() { "描いた等価回路を直す…" } else { "等価回路を描いてモデルにする…" };
            if crate::widgets::unless(ui, why, egui::Button::new(i18n::tr(label)))
                .on_hover_text(i18n::tr("ひな形の無い部品 (スイッチ・ヒューズ・トランス・リレーなど) のモデルを、抵抗・コンデンサ・式の電源・スイッチなどを回路図のように並べて作ります。SPICE の文を書く必要はありません。描いた図は部品に残るので、あとで直せます"))
                .clicked()
            {
                self.request = Some(FormRequest::DrawModel);
            }
            if self.model_sheet.is_none()
                && self.sim != SimChoice::None
                && !self.sim_text.trim().is_empty()
                && ui.button(i18n::tr("いまのモデルを図にする…")).on_hover_text(i18n::tr("下に入っているモデルの文 (かんたん作成で作ったもの・貼り付けたもの) を、等価回路の図に直して開きます。中身を見ながら値や素子を変えて、またモデルに戻せます。中で別のモデルを呼ぶものなど、図に直せないときは、どの行かを出してそのままにします")).clicked()
            {
                self.request = Some(FormRequest::DrawModelText);
            }
            if self.model_sheet.is_some() {
                let parts = self.model_sheet.as_ref().map_or(0, |s| s.sch.components.iter().filter(|c| !c.kind.is_power_symbol()).count());
                ui.label(egui::RichText::new(i18n::trf!("素子 {parts} 個の図があります")).small().weak());
                if ui.small_button("×").on_hover_text(i18n::tr("描いた図を部品から外します (下のモデルの文はそのままです)")).clicked() {
                    self.model_sheet = None;
                }
            }
        });
        if let Some(why) = self.draw_refused.clone() {
            ui.horizontal_wrapped(|ui| {
                ui.colored_label(crate::theme::error(), why);
                if ui.small_button("×").on_hover_text(i18n::tr("この知らせを消します")).clicked() {
                    self.draw_refused = None;
                }
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_data_sheets_figures_have_short_names() {
        let f = PartForm {
            rt_v: "40".into(),
            rt_rows: "順方向電圧 Vf | 0.9V | IF = 1A\nオン抵抗 RDS(on) | 50 mΩ | \n入力電圧の範囲 | 3〜5 V | \nCiss | 1.2 nF | \nVf | 2 V | \n温度 Tj | 85 % |".into(),
            ..Default::default()
        };
        let v: Vec<(String, f64)> = f.data_values().into_iter().map(|(k, v, _)| (k, v)).collect();
        // (a row without a Latin name has none; the first of two of one name counts)
        for ((k, x), (wk, wx)) in v.iter().zip([("VMAX", 40.0), ("VF", 0.9), ("RDSON", 0.05), ("CISS", 1.2e-9), ("TJ", 85.0)]) {
            assert!(k == wk && (x / wx - 1.0).abs() < 1e-9, "{v:?}");
        }
        assert_eq!(v.len(), 5, "{v:?}");
    }

    #[test]
    fn the_pins_that_are_not_connected_have_no_terminal() {
        let f = PartForm { pins_text: "1 IN\n2 NC\n3 GND\n4 OUT right".into(), ..Default::default() };
        let t = f.model_terminals(false).unwrap();
        assert_eq!(t.iter().map(|t| t.0.number.as_str()).collect::<Vec<_>>(), ["1", "3", "4"]);
        assert_eq!(t[2].1, PinSide::Right);
        assert!(PartForm { pins_text: String::new(), ..Default::default() }.model_terminals(false).is_err());
    }
}
