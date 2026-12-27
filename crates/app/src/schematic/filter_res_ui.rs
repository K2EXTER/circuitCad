//! "フィルタの共振の点検" (candidate O3): every LC or bead filter of the supply lines, the peak its resonance makes, two dampings
//! tried in the circuit and, in front of a DC-DC converter, Middlebrook's condition (`sim_core::filterres`). The gain of the
//! chosen filter, before and with each damping, goes to the waveform viewer.

use super::*;
use sim_core::filterres::{filter_resonance, FilterReport};

pub(crate) struct FilterResUi {
    pub(super) result: Option<Result<FilterReport, String>>,
    /// The filter whose curves the viewer shows.
    sel: usize,
    plot: PlotState,
    /// The waveform viewer shows the curves (closed with its ×, opened again from the section).
    pub(super) open: bool,
}

impl Default for FilterResUi {
    fn default() -> Self {
        Self { result: None, sel: 0, plot: PlotState::log(10.0, 1e8), open: false }
    }
}

impl FilterResUi {
    pub fn has_result(&self) -> bool {
        self.result.is_some()
    }
    pub fn has_curves(&self) -> bool {
        self.open && matches!(self.result, Some(Ok(_)))
    }
}

impl SchEditor {
    /// Checks every filter; with a DC-DC converter on the sheet the transient run comes first (its output's voltage and, for
    /// Middlebrook's condition, its input power).
    pub fn run_filter_res(&mut self) {
        if sim_core::filterres::has_converter(&self.sch) && self.tran.as_ref().is_none_or(|t| t.signature != self.signature()) {
            self.run_tran();
        }
        let sig = self.signature();
        let result = (|| {
            let c = self.sim_circuit().map_err(|e| e.join(" / "))?;
            let tran = self.tran.as_ref().filter(|t| t.signature == sig).and_then(|t| t.outcome.as_ref().ok());
            filter_resonance(&self.sch, &c, tran)
        })();
        self.status = match &result {
            Ok(r) => {
                let ringing = r.checks.iter().filter(|k| k.rings() || k.middlebrook_tight()).count();
                if ringing == 0 {
                    format!("フィルタの共振の点検: {} 個とも山は抑えられています", r.checks.len())
                } else {
                    format!("フィルタの共振の点検: {} 個のうち {ringing} 個に直す所があります", r.checks.len())
                }
            }
            Err(e) => format!("フィルタの共振の点検ができませんでした: {e}"),
        };
        self.filter_res.sel = 0;
        self.filter_res.plot = PlotState::log(10.0, 1e8);
        self.filter_res.open = result.is_ok();
        if result.is_ok() {
            self.wave_mode = WaveMode::FilterRes;
        }
        self.filter_res.result = Some(result);
        self.mark_made("filterres");
    }

    pub(super) fn panel_filter_res(&mut self, ui: &mut egui::Ui) {
        let mut run = false;
        ui.horizontal(|ui| {
            run = ui
                .button(i18n::tr("点検する"))
                .on_hover_text(i18n::tr("電源の線のコイル・フェライトビーズと、その先のコンデンサ (LC のフィルタ) を探し、共振で雑音を持ち上げる山の高さ・周波数・Q を出します。抑えるダンピングを 2 通り回路で試し、DC-DC の入力のフィルタなら Middlebrook の条件も見ます。DC-DC があれば、先に過渡解析を実行します"))
                .clicked();
            crate::icons::help(ui, "ダンピングの値は回路で試した結果です。電解コンデンサは ESR が案の値に近いもの (データシートの 100 kHz の ESR) を選びます。山の高さは部品の損失 (DCR・ESR) で決まるので、値に書いておくと実物に近くなります。フィルタの名前を押すと、伝達のグラフを出します");
        });
        if run {
            self.run_filter_res();
        }
        let Some(result) = &self.filter_res.result else { return };
        let r = match result {
            Ok(r) => r,
            Err(e) => {
                ui.colored_label(crate::theme::error(), i18n::tr_dyn(e));
                return;
            }
        };
        let mut pick = None;
        egui::ScrollArea::horizontal().id_salt("filter_res_scroll").show(ui, |ui| {
            egui::Grid::new("filter_res_grid").num_columns(7).striped(true).spacing([10.0, 3.0]).show(ui, |ui| {
                let heads = [
                    ("フィルタ", "コイル・ビーズと、その先から GND へのコンデンサ。押すとグラフに出します"),
                    ("共振", "入力から出力への伝達がいちばん大きい周波数 f0"),
                    ("山", "f0 で、低い周波数より何 dB 大きく出すか。2 dB 以上は ⚠"),
                    ("Q", "共振の鋭さ。山の高さの倍率とほぼ同じ"),
                    ("Z0", "√(L/C)。ダンピングの抵抗はこれを基準に決めます"),
                    ("出力 Z の山", "電源を切ってフィルタの出力から見たインピーダンスの山 (≈ Q·Z0)。DC-DC の入力の負性抵抗と比べる値"),
                    ("Middlebrook", "DC-DC の入力のフィルタのとき: 負性抵抗 Vin²/Pin がフィルタの出力インピーダンスの山より何 dB 大きいか。10 dB 以上ほしい"),
                ];
                for (h, tip) in heads {
                    ui.label(egui::RichText::new(i18n::tr_dyn(h)).strong()).on_hover_text(i18n::tr_dyn(tip));
                }
                ui.end_row();
                for (k, c) in r.checks.iter().enumerate() {
                    let name = format!("{} → {}", c.filter.part, c.filter.caps.join("・"));
                    if ui.selectable_label(self.filter_res.sel == k && self.filter_res.open, name).on_hover_text(i18n::tr_dyn(&c.hint)).clicked() {
                        pick = Some(k);
                    }
                    ui.label(eng(c.f0, "Hz"));
                    let peak = format!("{}{:.1} dB", if c.rings() { "⚠ " } else { "" }, c.peak_db);
                    ui.label(if c.rings() { egui::RichText::new(peak).color(crate::theme::warn()) } else { egui::RichText::new(peak) });
                    ui.label(if c.q >= 100.0 { "> 100".to_string() } else { format!("{:.1}", c.q) });
                    ui.label(eng(c.z0, "Ω"));
                    ui.label(eng(c.zout_peak, "Ω"));
                    match &c.middlebrook {
                        Some(m) => {
                            let t = format!("{:.0} dB (|Rin| {})", m.margin_db, eng(m.rin, "Ω"));
                            let color = if c.middlebrook_tight() { crate::theme::warn() } else { crate::theme::ok() };
                            ui.label(egui::RichText::new(t).color(color));
                        }
                        None => {
                            ui.label("—");
                        }
                    }
                    ui.end_row();
                }
            });
        });
        for c in &r.checks {
            let color = if c.rings() || c.middlebrook_tight() { crate::theme::warn() } else { crate::theme::ok() };
            ui.horizontal_wrapped(|ui| {
                ui.label(egui::RichText::new(format!("{}: {}", c.filter.part, i18n::tr_dyn(&c.summary))).small().color(color));
                crate::icons::help(ui, &c.hint);
            });
        }
        for n in &r.notes {
            ui.label(egui::RichText::new(i18n::tr_dyn(n)).small().weak());
        }
        if let Some(k) = pick {
            self.filter_res.sel = k;
            self.filter_res.open = true;
            self.wave_mode = WaveMode::FilterRes;
        }
    }

    pub(super) fn filter_res_wave_panel(&mut self, ui: &mut egui::Ui) {
        let Some(Ok(r)) = &self.filter_res.result else { return };
        let Some(c) = r.checks.get(self.filter_res.sel) else { return };
        let mut close = false;
        ui.horizontal(|ui| {
            crate::widgets::heading_inline(ui, i18n::trf!("フィルタの伝達: {} ({} → {})", c.filter.part, c.filter.input, c.filter.output))
                .on_hover_text(i18n::tr("0 dB = 入ったのと同じ大きさで出る。0 dB より上の山は、その周波数の雑音を大きくしています"));
            if crate::widgets::close_x(ui, "フィルタの伝達の表示") {
                close = true;
            }
            plot::help_button(ui);
            ui.small(i18n::tr("白 = いまの回路 / 色 = ダンピングを足したとき"));
        });
        let mut owned: Vec<(String, egui::Color32, &[f64])> = vec![(i18n::tr("いまの回路").to_string(), Color32::from_gray(230), &c.gain_db)];
        for (k, d) in c.damping.iter().enumerate() {
            owned.push((i18n::tr_dyn(&d.label).to_string(), plot::series(k), &d.curve));
        }
        let traces: Vec<Trace> = owned.iter().map(|(n, col, v)| Trace { name: n, color: *col, t: &c.freq, v, dots: false }).collect();
        let style = Style { unit: " dB", x_unit: "Hz", x_name: "f", plain_y: true, db_ref: None };
        let (rect, _) = ui.allocate_exact_size(ui.available_size(), Sense::hover());
        plot::draw_group(ui, rect, egui::Id::new("filter_res_plot"), &traces, &mut self.filter_res.plot, 0, &style, true);
        if close {
            self.filter_res.open = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The sample without its transient run (fast): the LC rings and both dampings are offered; the section and the viewer draw.
    #[test]
    fn the_sample_filter_rings_and_the_viewer_draws() {
        let mut e = SchEditor::default();
        e.load_path(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples/input_filter_middlebrook.schjson"));
        let c = e.sim_circuit().unwrap();
        let r = filter_resonance(&e.sch, &c, None).unwrap();
        let k = r.checks.iter().find(|k| k.filter.part == "L2").unwrap();
        assert!(k.rings() && k.damping.len() == 2 && k.filter.feeds == ["U1"], "{k:?}");
        e.filter_res.result = Some(Ok(r));
        e.filter_res.open = true;
        e.wave_mode = WaveMode::FilterRes;
        let ctx = egui::Context::default();
        let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 900.0))), ..Default::default() };
        let mut out = ctx.run_ui(input, |ui| {
            e.panel_filter_res(ui);
            e.filter_res_wave_panel(ui);
        });
        assert!(e.has_wave());
        out.textures_delta.clear();
    }
}
