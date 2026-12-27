//! "バイパスコンデンサの反共振" (AA7): the peaks that capacitors of different values make together on a supply, and changes that take
//! them down (`sim_core::antires`). The impedance of the chosen net, before and with each change, goes to the waveform viewer.

use super::*;
use sim_core::antires::{bypass_check, AntiresReport, AntiresSettings};

pub(crate) struct AntiresUi {
    target: String,
    pub(super) result: Option<Result<AntiresReport, String>>,
    /// The net whose curves the viewer shows.
    sel: usize,
    plot: PlotState,
    pub(super) open: bool,
}

impl Default for AntiresUi {
    fn default() -> Self {
        Self { target: "0.5".into(), result: None, sel: 0, plot: PlotState::log(1e4, 2e8), open: false }
    }
}

impl AntiresUi {
    pub fn has_result(&self) -> bool {
        self.result.is_some()
    }
    pub fn has_curves(&self) -> bool {
        self.open && matches!(self.result, Some(Ok(_)))
    }
}

/// Ω as dB, for the viewer: 0 dB = 1 Ω.
fn db(ohm: &[f64]) -> Vec<f64> {
    ohm.iter().map(|x| 20.0 * x.max(1e-9).log10()).collect()
}

fn short(x: f64, unit: &str) -> String {
    let p = if x > 0.0 { 10f64.powf(2.0 - x.log10().floor()) } else { 1.0 };
    eng((x * p).round() / p, unit)
}

impl SchEditor {
    pub fn run_antires(&mut self, target: Option<&str>) {
        if let Some(t) = target {
            self.antires.target = t.into();
        }
        let result = (|| {
            let target = parse_value(&self.antires.target).filter(|v| *v > 0.0).ok_or("目標のインピーダンスを、0 より大きい数 (Ω) で入れてください (例: 0.5)")?;
            let c = self.sim_circuit().map_err(|e| e.join(" / "))?;
            // the DC on each net: a ceramic loses capacitance under it. A circuit without an operating point is checked at 0 V
            let dc = dc_op(&c).ok();
            bypass_check(&self.sch, &c, dc.as_ref(), &AntiresSettings { target, ..Default::default() })
        })();
        self.status = match &result {
            Ok(r) => match r.checks.iter().filter(|k| k.worst().is_some()).count() {
                0 => format!("バイパスコンデンサの反共振: {} 本のネットとも、目標の下です", r.checks.len()),
                n => format!("バイパスコンデンサの反共振: {} 本のネットのうち {n} 本に、目標を超える山があります", r.checks.len()),
            },
            Err(e) => format!("反共振の点検ができませんでした: {e}"),
        };
        self.antires.sel = 0;
        self.antires.plot = PlotState::log(1e4, 2e8);
        self.antires.open = result.is_ok();
        if result.is_ok() {
            self.wave_mode = WaveMode::Antires;
        }
        self.antires.result = Some(result);
        self.mark_made("antires");
    }

    pub(super) fn panel_antires(&mut self, ui: &mut egui::Ui) {
        let mut run = false;
        ui.horizontal(|ui| {
            ui.label(i18n::tr("目標"));
            ui.add(egui::TextEdit::singleline(&mut self.antires.target).desired_width(40.0))
                .on_hover_text(i18n::tr("電源のインピーダンスをこれより下に保ちます。目安は「許せる電圧の揺れ ÷ 電流の変化」。3.3V の 5% (0.165V) で電流が 0.3A 変わるなら 約 0.5Ω です"));
            ui.label("Ω");
            run = ui
                .button(i18n::tr("点検する"))
                .on_hover_text(i18n::tr("GND との間に値の違うコンデンサが 2 個以上あるネットを全部調べ、並べたときのインピーダンスの山を探します。目標を超えた山には、直し方を計算して効く順に並べます"))
                .clicked();
            crate::icons::help(ui, "コンデンサは、ある周波数から上ではコイルとして働きます (ESL と配線の分)。10µF がもうコイルになり、100nF がまだコンデンサの間の周波数で、2 つは並列に共振して、インピーダンスが 1 個のときより高くなります。これが反共振です。山は、損失 (ESR) が小さいほど、値が離れているほど高くなります。同じ値を何個も並べると起きません。ネットの名前を押すと、グラフを出します");
        });
        if run {
            self.run_antires(None);
        }
        let Some(result) = &self.antires.result else { return };
        let r = match result {
            Ok(r) => r,
            Err(e) => {
                ui.colored_label(crate::theme::error(), i18n::tr_dyn(e));
                return;
            }
        };
        let mut pick = None;
        egui::ScrollArea::horizontal().id_salt("antires_scroll").show(ui, |ui| {
            egui::Grid::new("antires_grid").num_columns(5).striped(true).spacing([10.0, 3.0]).show(ui, |ui| {
                let heads = [
                    ("ネット", "コンデンサが並んだネット。押すとグラフに出します"),
                    ("山", "インピーダンスの山の高さ。目標を超えたものは ⚠"),
                    ("周波数", "山の周波数"),
                    ("Q", "共振の鋭さ。大きいほど損失が足りません"),
                    ("作っている 2 個", "コイルとして働いている部品 と、コンデンサとして働いている部品"),
                ];
                for (h, tip) in heads {
                    ui.label(egui::RichText::new(i18n::tr_dyn(h)).strong()).on_hover_text(i18n::tr_dyn(tip));
                }
                ui.end_row();
                for (k, c) in r.checks.iter().enumerate() {
                    if c.peaks.is_empty() {
                        if ui.selectable_label(self.antires.sel == k && self.antires.open, &c.net).clicked() {
                            pick = Some(k);
                        }
                        ui.label(i18n::tr("なし"));
                        ui.end_row();
                    }
                    for p in &c.peaks {
                        if ui.selectable_label(self.antires.sel == k && self.antires.open, &c.net).on_hover_text(i18n::tr_dyn(&c.hint)).clicked() {
                            pick = Some(k);
                        }
                        let text = format!("{}{}", if p.over { "⚠ " } else { "" }, short(p.ohm, "Ω"));
                        ui.label(if p.over { egui::RichText::new(text).color(crate::theme::warn()) } else { egui::RichText::new(text) });
                        ui.label(short(p.freq, "Hz"));
                        ui.label(format!("{:.1}", p.q));
                        ui.label(format!("{} + {}", p.coil, p.cap));
                        ui.end_row();
                    }
                }
            });
        });
        for (n, c) in r.checks.iter().enumerate() {
            let over = c.worst().is_some();
            ui.horizontal_wrapped(|ui| {
                ui.label(egui::RichText::new(format!("{}: {}", c.net, i18n::tr_dyn(&c.summary))).small().color(if over { crate::theme::warn() } else { crate::theme::ok() }));
                crate::icons::help(ui, &c.hint);
            });
            for (k, x) in c.remedies.iter().enumerate() {
                let left = if x.peak > 0.0 { i18n::trf!("山は {}", short(x.peak, "Ω")) } else { i18n::tr("山なし").to_string() };
                ui.horizontal_wrapped(|ui| {
                    // the colour of its curve, while the viewer shows this net
                    if self.antires.open && self.antires.sel == n {
                        ui.label(egui::RichText::new("■").small().color(plot::series(k)));
                    }
                    ui.label(egui::RichText::new(format!("{} → {left}", i18n::tr_dyn(&x.label))).small());
                });
            }
        }
        for n in &r.notes {
            ui.label(egui::RichText::new(i18n::tr_dyn(n)).small().weak());
        }
        if let Some(k) = pick {
            self.antires.sel = k;
            self.antires.open = true;
            self.wave_mode = WaveMode::Antires;
        }
    }

    pub(super) fn antires_wave_panel(&mut self, ui: &mut egui::Ui) {
        let Some(Ok(r)) = &self.antires.result else { return };
        let Some(c) = r.checks.get(self.antires.sel) else { return };
        let mut close = false;
        ui.horizontal(|ui| {
            crate::widgets::heading_inline(ui, i18n::trf!("{} のコンデンサのインピーダンス", c.net)).on_hover_text(i18n::tr("縦は 1Ω を 0 dB とした大きさ。−20 dB が 0.1Ω、+20 dB が 10Ω です"));
            if crate::widgets::close_x(ui, "反共振の表示") {
                close = true;
            }
            plot::help_button(ui);
            ui.small(i18n::tr("0 dB = 1Ω。白 = いまの回路 / 灰色 = 目標 / 色 = 直し方 (左の一覧の ■ と同じ色)"));
        });
        let target = 20.0 * parse_value(&self.antires.target).unwrap_or(0.5).max(1e-9).log10();
        let mut owned: Vec<(String, egui::Color32, Vec<f64>)> = vec![(i18n::tr("いまの回路").to_string(), Color32::from_gray(230), db(&c.ohm)), (i18n::tr("目標").to_string(), Color32::from_gray(120), vec![target; c.freq.len()])];
        for (k, x) in c.remedies.iter().enumerate() {
            owned.push((i18n::tr_dyn(&x.label).to_string(), plot::series(k), db(&x.curve)));
        }
        let traces: Vec<Trace> = owned.iter().map(|(n, col, v)| Trace { name: n, color: *col, t: &c.freq, v, dots: false }).collect();
        let style = Style { unit: " dBΩ", x_unit: "Hz", x_name: "f", plain_y: true, db_ref: None };
        let (rect, _) = ui.allocate_exact_size(ui.available_size(), Sense::hover());
        plot::draw_group(ui, rect, egui::Id::new("antires_plot"), &traces, &mut self.antires.plot, 0, &style, true);
        if close {
            self.antires.open = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sample_shows_its_peak_and_the_viewer_draws() {
        let mut e = SchEditor::default();
        e.load_path(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples/bypass_antiresonance.schjson"));
        e.run_antires(None);
        let r = e.antires.result.as_ref().unwrap().as_ref().unwrap();
        assert!(r.checks[0].worst().is_some() && !r.checks[0].remedies.is_empty(), "{:?}", r.checks[0].summary);
        // the second net of the sample has three equal ones: nothing to find there
        assert_eq!(r.checks.len(), 1);
        assert!(e.has_wave());
        let ctx = egui::Context::default();
        let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 900.0))), ..Default::default() };
        let mut out = ctx.run_ui(input, |ui| {
            e.panel_antires(ui);
            e.antires_wave_panel(ui);
        });
        out.textures_delta.clear();
        e.antires.target = "x".into();
        e.run_antires(None);
        assert!(!e.has_wave() && e.status.contains("目標"));
    }
}
