//! "実測の条件で計算する" (L16), in the spec section: the room's temperature, the generators' output resistance and the values read off
//! the actual parts, in every analysis while the switch is on (`sim_core::asbuilt`). The drawing keeps its nominal values. Saved
//! with the sheet's bench recordings.

use super::*;
use sim_core::asbuilt::{read_pairs, value_kind, AsBuilt};

/// The boxes as typed.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BenchCond {
    pub on: bool,
    pub room: String,
    /// Voltage source → its output resistance; part → its measured value.
    pub sources: std::collections::BTreeMap<String, String>,
    pub parts: std::collections::BTreeMap<String, String>,
}

#[derive(Default)]
pub(crate) struct BenchCondUi {
    /// "まとめて入れる": the pasted list, and what was wrong with it.
    paste: String,
    error: Option<String>,
}

impl BenchCond {
    pub fn is_empty(&self) -> bool {
        self.room.trim().is_empty() && self.sources.is_empty() && self.parts.is_empty()
    }

    pub fn to_json(&self) -> serde_json::Value {
        serde_json::json!({ "on": self.on, "room": self.room, "sources": self.sources, "parts": self.parts })
    }

    pub fn from_json(v: &serde_json::Value) -> BenchCond {
        let map = |k: &str| -> std::collections::BTreeMap<String, String> { v.get(k).and_then(|m| m.as_object()).map(|m| m.iter().filter_map(|(r, x)| Some((r.clone(), x.as_str()?.to_string()))).collect()).unwrap_or_default() };
        BenchCond { on: v.get("on").and_then(|x| x.as_bool()).unwrap_or(false), room: v.get("room").and_then(|x| x.as_str()).unwrap_or_default().to_string(), sources: map("sources"), parts: map("parts") }
    }

    /// The conditions the analyses take, while the switch is on. A box that does not read is left out (it is red in the panel).
    pub fn active(&self) -> Option<AsBuilt> {
        let read = |m: &std::collections::BTreeMap<String, String>| m.iter().filter_map(|(r, t)| Some((r.clone(), parse_value(t).filter(|v| *v > 0.0)?))).collect();
        let c = AsBuilt { room_c: room_value(&self.room), source_ohm: read(&self.sources), actual: read(&self.parts) };
        (self.on && !c.is_empty()).then_some(c)
    }

    /// The room's temperature, while the switch is on.
    pub fn room(&self) -> Option<f64> {
        room_value(&self.room).filter(|_| self.on)
    }

    /// What is in it, in a few words ("18 ℃・V1 に 50Ω・部品 6 個").
    pub(super) fn words(&self) -> String {
        let mut w = vec![];
        if let Some(t) = room_value(&self.room) {
            w.push(format!("{t} ℃"));
        }
        w.extend(self.sources.iter().filter_map(|(r, t)| Some(i18n::trf!("{r} に {}", eng(parse_value(t)?, "Ω")))));
        let n = self.parts.values().filter(|t| parse_value(t).is_some()).count();
        if n > 0 {
            w.push(i18n::trf!("部品 {n} 個"));
        }
        w.join(if i18n::is_ja() { "・" } else { ", " })
    }
}

fn room_value(t: &str) -> Option<f64> {
    t.trim().parse::<f64>().ok().filter(|t| *t > -273.0 && *t < 1000.0)
}

/// A box of a map: typed text in, nothing kept when it is empty. Red when it does not read.
fn map_box(ui: &mut egui::Ui, map: &mut std::collections::BTreeMap<String, String>, key: &str, width: f32, hint: &str, tip: &str) {
    let mut text = map.get(key).cloned().unwrap_or_default();
    let bad = !text.trim().is_empty() && parse_value(&text).is_none_or(|v| v <= 0.0);
    let mut edit = egui::TextEdit::singleline(&mut text).desired_width(width).min_size(egui::vec2(width, 0.0)).hint_text(hint);
    if bad {
        edit = edit.text_color(crate::theme::error());
    }
    if ui.add(edit).on_hover_text(tip).changed() {
        if text.trim().is_empty() {
            map.remove(key);
        } else {
            map.insert(key.to_string(), text);
        }
    }
}

impl SchEditor {
    /// The line that says the results are not those of the drawn values, with a way out.
    pub(super) fn bench_cond_note(&mut self, ui: &mut egui::Ui) {
        if self.bench.cond.active().is_none() {
            return;
        }
        ui.horizontal(|ui| {
            ui.colored_label(crate::theme::ok(), i18n::trf!("実測の条件で計算中 ({})", self.bench.cond.words()))
                .on_hover_text(i18n::tr("回路図の値ではなく、「スペック」の「実測の条件」に入れた部屋の温度・発生器の出力抵抗・部品の実測値で計算しています。回路図の値は変わっていません"));
            if ui.small_button(i18n::tr("解除")).on_hover_text(i18n::tr("回路図の値での計算に戻します。入れた値は残ります")).clicked() {
                self.bench.cond.on = false;
            }
        });
    }

    pub(super) fn panel_bench_cond(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            let empty = self.bench.cond.is_empty();
            let why = empty.then_some("先に下の「実測の条件」に、部屋の温度か、測った部品の値を入れてください");
            let before = self.bench.cond.on;
            let r = crate::widgets::unless(ui, why, egui::Checkbox::new(&mut self.bench.cond.on, i18n::tr("実測の条件で計算する")));
            r.on_hover_text(i18n::tr("組んだ基板の値と比べるとき、シミュレーションの側を実物の条件に合わせます。部屋の温度・発生器の出力抵抗・部品を測った値を、全部の解析に入れます。回路図の値は変わりません"));
            crate::icons::help(ui, "実測とのずれには、部品の値や部屋の温度で説明できる分があります。たとえばダイオードの電圧は 10 ℃ 低いと約 20 mV 高くなり、発生器の 50 Ω は、1 kΩ のフィルタの立ち上がりを数 % 遅くします。それを入れてもまだ残る差が、モデルや測り方の差です。DC・過渡・AC・ノイズ・ばらつきなどに効きます。故障の練習とパラメータスイープは、回路図の値のままです");
            if before != self.bench.cond.on {
                self.status = if self.bench.cond.on { "実測の条件を入れました。解析をやり直すと、結果に入ります".into() } else { "回路図の値に戻しました。解析をやり直すと、結果に入ります".into() };
            }
        });
        let id = ui.make_persistent_id("bench_cond_fold");
        egui::CollapsingHeader::new(i18n::tr("実測の条件")).id_salt(id).default_open(!self.bench.cond.is_empty()).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(i18n::tr("部屋の温度"));
                ui.add(egui::TextEdit::singleline(&mut self.bench.cond.room).desired_width(40.0).hint_text("27")).on_hover_text(i18n::tr("測ったときの部屋の温度。空欄なら「回路の温度」(標準 27 ℃) のままです"));
                ui.label("℃");
            });
            let sources: Vec<String> = self.sch.components.iter().filter(|c| c.kind == Kind::VSource).map(|c| c.refdes.clone()).collect();
            if !sources.is_empty() {
                ui.horizontal_wrapped(|ui| {
                    ui.label(i18n::tr("出力抵抗")).on_hover_text(i18n::tr("発生器や電源の中の抵抗。信号発生器はほとんどが 50 Ω です。安定化電源は空欄 (0 Ω) のままで構いません"));
                    for r in &sources {
                        ui.label(r);
                        map_box(ui, &mut self.bench.cond.sources, r, 40.0, "0", i18n::tr("この電源の出力抵抗 (Ω)。信号発生器なら 50"));
                    }
                });
            }
            let parts: Vec<(String, String, &'static str)> = self
                .sch
                .components
                .iter()
                .filter_map(|c| {
                    let unit = match value_kind(c)? {
                        'R' => "Ω",
                        'C' => "F",
                        _ => "H",
                    };
                    let v = c.value.split_whitespace().next()?;
                    parse_value(v)?;
                    Some((c.refdes.clone(), v.to_string(), unit))
                })
                .collect();
            egui::ScrollArea::vertical().id_salt("bench_cond_parts").max_height(170.0).show(ui, |ui| {
                egui::Grid::new("bench_cond_grid").num_columns(4).striped(true).spacing([10.0, 3.0]).show(ui, |ui| {
                    for h in ["部品", "回路図", "実測", "差"] {
                        ui.label(egui::RichText::new(i18n::tr_dyn(h)).strong());
                    }
                    ui.end_row();
                    for (r, v, unit) in &parts {
                        ui.label(r);
                        ui.label(format!("{v}{unit}"));
                        map_box(ui, &mut self.bench.cond.parts, r, 60.0, "", i18n::tr("基板に付ける前にテスタで測った値 (9.97k、101n のように)。空欄なら回路図の値です"));
                        let miss = self.bench.cond.parts.get(r).and_then(|t| parse_value(t)).zip(parse_value(v)).map(|(m, n)| (m / n - 1.0) * 100.0);
                        ui.label(miss.map_or(String::new(), |d| format!("{d:+.1} %")));
                        ui.end_row();
                    }
                });
            });
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut self.bench_cond_ui.paste).desired_width(170.0).hint_text("R1=9.97k, C1=101n"))
                    .on_hover_text(i18n::tr("測った値を並べて、まとめて入れます。表計算の「部品番号・値」の 2 列を貼り付けてもかまいません"));
                if ui.button(i18n::tr("まとめて入れる")).on_hover_text(i18n::tr("左に並べた値を、上の表に入れます")).clicked() {
                    self.paste_actual_values();
                }
            });
            if let Some(e) = &self.bench_cond_ui.error {
                ui.colored_label(crate::theme::error(), i18n::tr_dyn(e));
            }
        });
    }

    fn paste_actual_values(&mut self) {
        match read_pairs(&self.bench_cond_ui.paste) {
            Err(e) => self.bench_cond_ui.error = Some(e),
            Ok(list) => {
                let mut unknown = vec![];
                for (r, v) in &list {
                    match self.sch.components.iter().find(|c| c.refdes.eq_ignore_ascii_case(r) && value_kind(c).is_some()) {
                        Some(c) => {
                            self.bench.cond.parts.insert(c.refdes.clone(), format_value(*v));
                        }
                        None => unknown.push(r.clone()),
                    }
                }
                self.bench_cond_ui.error = (!unknown.is_empty()).then(|| i18n::trf!("回路図にない部品か、値を測れない種類です: {}", unknown.join("・")));
                if unknown.is_empty() {
                    self.bench_cond_ui.paste.clear();
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> SchEditor {
        let mut e = SchEditor::default();
        e.load_path(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples/bench_conditions.schjson"));
        e
    }

    #[test]
    fn the_conditions_move_the_results_mark_them_old_and_are_saved() {
        let mut e = sample();
        assert!(!e.bench.cond.is_empty(), "the sample brings its conditions");
        e.bench.cond.on = false;
        let vf = |e: &mut SchEditor| {
            e.run_dc();
            e.dc.as_ref().unwrap().outcome.as_ref().unwrap().voltage("A3").unwrap()
        };
        let (nominal, sig) = (vf(&mut e), e.signature());
        e.bench.cond.on = true;
        assert_ne!(e.signature(), sig, "results of the drawn values are out of date");
        let bench = vf(&mut e);
        assert!(bench - nominal > 0.014 && bench - nominal < 0.024, "18 °C: {nominal} → {bench}");
        let mut v = serde_json::json!({});
        with_bench(&mut v, &e.bench);
        assert_eq!(take_bench(&mut v), e.bench);
    }

    #[test]
    fn a_pasted_list_fills_the_table_and_the_panel_draws() {
        let mut e = sample();
        e.bench_cond_ui.paste = "r1\t999\nR9 1k".into();
        e.paste_actual_values();
        assert_eq!(e.bench.cond.parts["R1"], "999");
        assert!(e.bench_cond_ui.error.as_ref().unwrap().contains("R9"));
        let ctx = egui::Context::default();
        let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(400.0, 900.0))), ..Default::default() };
        let mut out = ctx.run_ui(input, |ui| {
            e.panel_bench_cond(ui);
            e.bench_cond_note(ui);
        });
        out.textures_delta.clear();
    }
}
