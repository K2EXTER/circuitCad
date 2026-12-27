//! "突入電流" (candidate T3): the current each supply gives the moment it is switched on, while the capacitors charge from nothing,
//! against the parts on the way (`sim_core::inrush`). The left panel holds the boxes, the button and one line per supply; the currents
//! (the supply's and each part's, with the ratings) and the table of numbers are in the waveform viewer under the sheet, like a
//! transient run (`inrush_wave_panel`).

use super::*;
use crate::plot::{self, PlotState, Style, Trace};
use sim_core::inrush::{inrush, Inrush, InrushSettings};

/// The boxes of the section (as typed), the last answer and its plot.
pub(crate) struct InrushUi {
    pub(super) r_source: String,
    pub(super) tstop: String,
    pub(super) view: Option<Result<(Vec<Inrush>, f64), String>>,
    /// The zoom and cursors of the plot in the waveform viewer.
    pub(super) plot: PlotState,
    /// The waveform viewer shows the answer (closed with its ×, opened again from the section).
    pub(super) open: bool,
}

impl Default for InrushUi {
    fn default() -> Self {
        Self { r_source: "0.1".into(), tstop: "20m".into(), view: None, plot: PlotState::new(1.0), open: false }
    }
}

/// The plot of a new answer: the whole run, shown from 0 to three times the longest surge (a tenth of the run at least), where the
/// currents change; the rest is a zoom out away.
fn first_plot(list: &[Inrush]) -> PlotState {
    let total = list.iter().filter_map(|x| x.wave.0.last().copied()).fold(0.0, f64::max).max(1e-9);
    let surge = list.iter().map(|x| x.surge_s).fold(0.0, f64::max);
    let mut st = PlotState::new(total);
    st.x = (0.0, (3.0 * surge).max(0.1 * total).min(total));
    st
}

impl SchEditor {
    pub fn run_inrush(&mut self) {
        self.inrush_job(false);
    }

    /// `run_inrush` on another thread, as the button does (command line `--inrush --bg`).
    pub fn start_inrush(&mut self) {
        self.inrush_job(true);
    }

    /// The transient runs of each supply: on another thread from the button (`run_job`), at once from the command line.
    fn inrush_job(&mut self, background: bool) {
        let ready = (|| {
            let r_source = parse_value(&self.inrush.r_source).filter(|r| *r >= 0.0).ok_or("電源の抵抗を 0 以上の数 (Ω) で入れてください (例: 0.1)")?;
            let tstop = parse_value(&self.inrush.tstop).filter(|t| *t > 0.0).ok_or("見る時間を 0 より大きい数 (秒) で入れてください (例: 20m)")?;
            let c = self.sim_circuit().map_err(|e| e.join(" / "))?;
            Ok::<_, String>((r_source, tstop, c))
        })();
        let sch = self.sch.clone();
        let compute = move || {
            let (r_source, tstop, c) = ready?;
            inrush(&sch, &c, &InrushSettings { r_source, tstop }).map(|v| (v, r_source))
        };
        self.run_job(background, "突入電流", compute, |s, result| {
            s.status = match &result {
                Ok((v, _)) => format!("突入電流: {}", v.iter().map(|x| format!("{} ピーク {}A", x.source, sim_core::format_value(x.peak))).collect::<Vec<_>>().join("、")),
                Err(e) => format!("突入電流を出せませんでした: {e}"),
            };
            if let Ok((v, _)) = &result {
                s.inrush.plot = first_plot(v);
                s.inrush.open = true;
                s.wave_mode = WaveMode::Inrush;
            }
            s.inrush.view = Some(result);
            s.mark_made("inrush");
        });
    }

    pub(super) fn panel_inrush(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label(i18n::tr("電源の抵抗"));
            ui.add(egui::TextEdit::singleline(&mut self.inrush.r_source).desired_width(44.0)).on_hover_text(i18n::tr("電源と配線の抵抗 (Ω)。理想の電源は抵抗 0 なので、ここで実物に近づけます。AC アダプタとケーブルで 0.1〜0.5Ω、実験用電源のリード線で 0.05Ω くらい。小さいほど突入電流は大きくなります"));
            ui.label("Ω");
            ui.label(i18n::tr("見る時間"));
            ui.add(egui::TextEdit::singleline(&mut self.inrush.tstop).desired_width(44.0)).on_hover_text(i18n::tr("電源を入れてから何秒までを見るか (例: 20m)。コンデンサが充電し終わり、電流が落ち着くまで"));
            ui.label("s");
        });
        if ui.button(i18n::tr("電源を入れて、突入電流を見る")).on_hover_text(i18n::tr("コンデンサが空の状態で電源を入れる過渡解析をして、電源から流れる電流のピーク・I²t (ヒューズや接点を温める量)・続く時間と、通り道の部品の電流を、部品の定格と比べます")).clicked() {
            self.start_inrush();
        }
        let Some(view) = &self.inrush.view else { return };
        let list = match view {
            Ok((v, _)) => v,
            Err(e) => {
                ui.colored_label(crate::theme::error(), i18n::tr_dyn(e));
                return;
            }
        };
        for x in list {
            let bad = x.large() || x.parts.iter().any(|p| p.over()) || x.did_not_recover();
            let color = if bad { crate::theme::warn() } else { crate::theme::ok() };
            ui.label(egui::RichText::new(i18n::trf!("{} ({}V): ピーク {}A", x.source, sim_core::format_value(x.volts), sim_core::format_value(x.peak))).color(color));
        }
        let shown = self.inrush.open && self.wave_mode == WaveMode::Inrush;
        if !shown && ui.button(i18n::tr("波形と表を下の窓で見る")).on_hover_text(i18n::tr("電流の波形と、部品ごとのピーク・定格の表を、回路図の下の波形の窓に出します")).clicked() {
            self.inrush.open = true;
            self.wave_mode = WaveMode::Inrush;
        }
        if shown {
            ui.label(egui::RichText::new(i18n::tr("電流の波形と表は、下の波形の窓にあります")).small().weak());
        }
    }

    /// The waveform viewer of the last answer: the numbers on the left, the currents on the right.
    pub(super) fn inrush_wave_panel(&mut self, ui: &mut egui::Ui) {
        let Some(Ok((list, r_source))) = &self.inrush.view else { return };
        let r_source = *r_source;
        let mut close = false;
        ui.horizontal(|ui| {
            crate::widgets::heading_inline(ui, "突入電流: 電源を入れた瞬間の電流");
            if crate::widgets::close_x(ui, "突入電流の表示") {
                close = true;
            }
            plot::help_button(ui);
            ui.small(i18n::tr("白い線 = 電源から流れる電流 / 色の線 = 部品のピンの電流 / 同じ色の薄い横の線 = その部品の定格"));
        });
        let amps = |a: f64| format!("{}A", sim_core::format_value(a));
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(320.0);
                egui::ScrollArea::vertical().id_salt("inrush_numbers").auto_shrink([false, false]).show(ui, |ui| {
                    // the parts are numbered as the plot colours them
                    let mut k = 0;
                    for x in list {
                        let color = if x.large() || x.parts.iter().any(|p| p.over()) { crate::theme::warn() } else { crate::theme::ok() };
                        ui.label(egui::RichText::new(i18n::trf!("{} ({}V): ピーク {} ({}s)", x.source, sim_core::format_value(x.volts), amps(x.peak), sim_core::format_value(x.t_peak))).strong().color(color));
                        egui::Grid::new(("inrush_grid", &x.source)).num_columns(2).spacing([16.0, 3.0]).show(ui, |ui| {
                            ui.label(i18n::tr("落ち着いたときの電流"));
                            ui.label(amps(x.steady)).on_hover_text(i18n::tr("DC 動作点の電流。ピークがこの何倍かが、突入の大きさです"));
                            ui.end_row();
                            ui.label(i18n::tr("I²t"));
                            ui.label(format!("{} A²s", sim_core::format_value(x.i2t))).on_hover_text(i18n::tr("電流の 2 乗を時間で積んだもの。ヒューズが溶ける・接点が傷むのは、この量で決まります。ヒューズのデータシートの「溶断 I²t」より十分小さいこと"));
                            ui.end_row();
                            ui.label(i18n::tr("続く時間"));
                            ui.label(format!("{}s", sim_core::format_value(x.surge_s))).on_hover_text(i18n::tr("電流が、落ち着いたときの 2 倍とピークの 1 割のどちらよりも大きい間"));
                            ui.end_row();
                        });
                        if !x.parts.is_empty() {
                            egui::Grid::new(("inrush_parts", &x.source)).num_columns(3).striped(true).spacing([16.0, 2.0]).show(ui, |ui| {
                                for h in ["部品", "ピーク", "定格"] {
                                    ui.label(egui::RichText::new(i18n::tr(h)).small().strong());
                                }
                                ui.end_row();
                                for p in &x.parts {
                                    let c = if p.over() { crate::theme::warn() } else { ui.visuals().text_color() };
                                    ui.label(egui::RichText::new(format!("━ {}", p.part)).color(plot::series(k))).on_hover_text(i18n::tr("グラフの線の色"));
                                    k += 1;
                                    ui.label(egui::RichText::new(amps(p.peak)).color(c));
                                    ui.label(p.rated.map_or("—".to_string(), amps)).on_hover_text(i18n::tr("部品のデータの電流の定格。無ければ —"));
                                    ui.end_row();
                                }
                            });
                        }
                        if x.did_not_recover() {
                            ui.label(egui::RichText::new(i18n::trf!("・電源を入れたあと、電流が落ち着いたときの値 ({}) に戻りません (終わりで {})。ヒューズが切れたか、何かがラッチした可能性があります", amps(x.steady), amps(x.end))).small().color(crate::theme::error()));
                        }
                        for p in x.parts.iter().filter(|p| p.over()) {
                            ui.label(egui::RichText::new(i18n::trf!("・{} の電流が定格を超えます。ヒューズならスローブロー (タイムラグ) にするか、突入を抑えます。ダイオードはデータシートのサージ電流 (IFSM) と比べます", p.part)).small().color(crate::theme::warn()));
                        }
                        if x.large() {
                            let ohms = x.limit_ohms(x.target(), r_source);
                            ui.label(
                                egui::RichText::new(i18n::trf!(
                                    "・ピークが、落ち着いたときの {:.0} 倍です。抑えるには、電源の入口に NTC サーミスタ (冷えているとき約 {}Ω で、温まると下がる) か抵抗を直列に入れる、レギュレータのソフトスタートを使う、入口のコンデンサを小さくする、があります",
                                    x.peak / x.steady.max(1e-3),
                                    sim_core::format_value(ohms)
                                ))
                                .small()
                                .color(crate::learn::NOTE),
                            );
                        }
                        ui.add_space(6.0);
                    }
                });
            });
            // the supply currents (thick), each part's (thin, its own colour) and the ratings (dashed: a flat line at the rating)
            let mut owned: Vec<(String, egui::Color32, &[f64], std::borrow::Cow<[f64]>)> = vec![];
            let mut k = 0;
            for x in list {
                let t = x.wave.0.as_slice();
                let i: Vec<f64> = x.wave.1.iter().map(|v| v.abs()).collect();
                owned.push((format!("I({})", x.source), Color32::from_gray(230), t, i.into()));
                for p in &x.parts {
                    let c = plot::series(k);
                    k += 1;
                    owned.push((format!("{} ({})", p.part, x.source), c, t, p.wave.as_slice().into()));
                    if let Some(r) = p.rated {
                        owned.push((i18n::trf!("{} の定格", p.part), c.gamma_multiply(0.6), t, vec![r; t.len()].into()));
                    }
                }
            }
            let traces: Vec<Trace> = owned.iter().map(|(n, c, t, v)| Trace { name: n, color: *c, t, v, dots: false }).collect();
            let style = Style { unit: "A", x_unit: "s", x_name: "t", plain_y: false, db_ref: None };
            let (rect, _) = ui.allocate_exact_size(ui.available_size(), Sense::hover());
            plot::draw_group(ui, rect, egui::Id::new("inrush_plot"), &traces, &mut self.inrush.plot, 0, &style, true);
        });
        if close {
            self.inrush.open = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The sample: 12 V → 1N4007 → 1000 µF → LM7805: a large peak, the diode over its 1 A, and the section draws.
    #[test]
    fn the_sample_shows_a_large_inrush() {
        let mut e = SchEditor::default();
        e.load_path(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples/inrush.schjson"));
        e.run_inrush();
        let (list, _) = e.inrush.view.as_ref().unwrap().as_ref().unwrap();
        let x = &list[0];
        assert!(x.large(), "{x:?}");
        assert!(x.parts.iter().any(|p| p.part == "D1" && p.over()), "{:?}", x.parts);
        let ctx = egui::Context::default();
        let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 900.0))), ..Default::default() };
        let mut out = ctx.run_ui(input, |ui| {
            e.panel_inrush(ui);
            e.inrush_wave_panel(ui);
        });
        assert!(e.has_wave() && e.wave_mode == WaveMode::Inrush);
        out.textures_delta.clear();
    }
}
