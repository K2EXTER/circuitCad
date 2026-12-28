//! "電源の検証プラン" (AA1): a supply through its start, loads, load and input jumps and a short, at each input voltage, as one table of
//! passes and fails (`sim_core::supplyplan`). The limits are judged when drawn: moving one does not solve again. A row's button shows the
//! output's waveforms of that test, a colour per input voltage.

use super::*;
use sim_core::settle::{load_candidates, SettleSettings};
use sim_core::supplyplan::{supply_plan, Move, PlanCell, PlanLimits, PlanReport, PlanRun, PlanSettings, PlanTest};
use std::sync::Arc;

pub(crate) struct SupplyPlanUi {
    source: String,
    volts: String,
    /// Empty: found from the circuit / as drawn.
    load: String,
    full: String,
    tstep: String,
    short: bool,
    /// nominal (V, empty: as measured), output ±%, ripple %, efficiency % (empty: none), overshoot %, step %, recovery (s)
    limits: [String; 7],
    result: Option<(String, Result<PlanReport, String>)>,
    /// The test whose waveforms the viewer shows.
    sel: PlanTest,
    plot: PlotState,
    pub(super) open: bool,
    watch: Option<Arc<sim_core::TranWatch>>,
}

impl Default for SupplyPlanUi {
    fn default() -> Self {
        Self {
            source: String::new(),
            volts: String::new(),
            load: String::new(),
            full: String::new(),
            tstep: "50n".into(),
            short: true,
            limits: ["", "3", "1", "", "5", "5", "500u"].map(String::from),
            result: None,
            sel: PlanTest::Overshoot,
            plot: PlotState::new(1e-3),
            open: false,
            watch: None,
        }
    }
}

impl SupplyPlanUi {
    pub fn has_result(&self) -> bool {
        self.result.is_some()
    }
    pub fn has_curves(&self) -> bool {
        self.open && matches!(self.result, Some((_, Ok(_))))
    }
    pub fn stop(&mut self) {
        if let Some(w) = self.watch.take() {
            w.stop.store(true, std::sync::atomic::Ordering::Relaxed);
        }
    }

    /// The answer and the circuit it is for.
    pub(super) fn report(&self) -> Option<&Result<PlanReport, String>> {
        self.result.as_ref().map(|(_, r)| r)
    }

    /// The limits as typed; a box that is not a number is taken as its default.
    pub(super) fn limits(&self) -> PlanLimits {
        let d = PlanLimits::default();
        let n = |k: usize| parse_value(&self.limits[k]).filter(|v| v.is_finite());
        let or = |k: usize, d: f64| n(k).filter(|v| *v > 0.0).unwrap_or(d);
        PlanLimits {
            nominal: n(0).filter(|v| *v != 0.0),
            volts_pct: or(1, d.volts_pct),
            ripple_pct: or(2, d.ripple_pct),
            efficiency_pct: n(3).filter(|v| *v > 0.0),
            overshoot_pct: or(4, d.overshoot_pct),
            step_pct: or(5, d.step_pct),
            recovery: or(6, d.recovery),
        }
    }
}

/// The waveform a test is read from.
pub(super) fn wave_of(r: &PlanRun, t: PlanTest) -> Option<&Move> {
    match t {
        PlanTest::StartTime | PlanTest::Overshoot => r.start.as_ref(),
        PlanTest::LoadUp | PlanTest::Recovery => r.load_up.as_ref(),
        PlanTest::LoadDown => r.load_down.as_ref(),
        PlanTest::LineUp => r.line_up.as_ref(),
        PlanTest::LineDown => r.line_down.as_ref(),
        PlanTest::ShortCoil => r.shorted.as_ref(),
        PlanTest::ShortBack => r.freed.as_ref(),
        PlanTest::Volts | PlanTest::Ripple | PlanTest::Efficiency => None,
    }
}

pub(super) fn cell_text(c: &PlanCell) -> String {
    match c.unit {
        // (no "-0.0")
        "%" => format!("{:.1} %", if c.value.abs() < 0.05 { 0.0 } else { c.value }),
        "s" => format!("{:.0} µs", 1e6 * c.value),
        u => eng(c.value, u),
    }
}

impl SchEditor {
    /// The boxes from the command line (`--supply-plan V1:9,12,24 [load]`).
    pub fn set_supply_plan(&mut self, input: &str, load: Option<&str>) {
        if let Some((s, v)) = input.split_once(':') {
            (self.supply_plan.source, self.supply_plan.volts) = (s.into(), v.into());
        }
        if let Some(l) = load {
            self.supply_plan.load = l.into();
        }
    }

    pub fn run_supply_plan(&mut self, background: bool) {
        self.supply_plan.stop();
        let sig = self.signature();
        let ui = &self.supply_plan;
        let settings = (|| {
            let input = self.plan_source().ok_or("入力の電源 (直流の電圧源) が、回路にありません")?;
            let volts = settle_ui::numbers(&self.supply_plan.volts, "入力の電圧")?;
            // empty: as drawn
            let volts = if volts.is_empty() { self.sch.components.iter().find(|c| c.refdes == input).and_then(|c| parse_value(&c.value)).into_iter().collect() } else { volts };
            let full = match ui.full.trim() {
                "" => None,
                t => Some(parse_value(t).filter(|v| *v > 0.0).ok_or("全負荷の電流を、0 より大きい数で入れてください (例: 2)")?),
            };
            let tstep = parse_value(&ui.tstep).filter(|v| *v > 0.0).ok_or("刻みを、0 より大きい数で入れてください (例: 50n)")?;
            let loads = if ui.load.is_empty() { vec![] } else { vec![ui.load.clone()] };
            let base = SettleSettings { tstep, loads, limit: 20e-3, ..Default::default() };
            let s = PlanSettings { base, input, volts, full, short: ui.short, short_for: 200e-6 };
            Ok::<_, String>((s, self.sim_circuit().map_err(|e| e.join(" / "))?))
        })();
        let watch = Arc::new(sim_core::TranWatch::default());
        self.supply_plan.watch = Some(watch.clone());
        let compute = move || {
            let (s, c) = settings?;
            supply_plan(&c, &s, Some(watch)).map_err(|e| e.to_string())
        };
        self.run_job(background, "電源の検証プラン", compute, move |s, r| {
            let ui = &mut s.supply_plan;
            ui.watch = None;
            ui.open = r.is_ok();
            s.status = match &r {
                Ok(r) => match r.failures(&ui.limits()) {
                    0 => "電源の検証プラン: 全部合格です".into(),
                    n => format!("電源の検証プラン: 不合格が {n} 個あります"),
                },
                Err(e) => format!("電源の検証プランを回せませんでした: {e}"),
            };
            ui.result = Some((sig, r));
            s.mark_made("supplyplan");
            if s.supply_plan.open {
                s.show_plan_wave(PlanTest::LoadUp);
            }
        });
    }

    fn plan_source(&self) -> Option<String> {
        if self.supply_plan.source.is_empty() { self.settle_sources().into_iter().next() } else { Some(self.supply_plan.source.clone()) }
    }

    fn show_plan_wave(&mut self, t: PlanTest) {
        let Some((_, Ok(r))) = &self.supply_plan.result else { return };
        let end = r.runs.iter().filter_map(|r| wave_of(r, t)).filter_map(|m| m.wave.t.last()).copied().fold(0.0, f64::max);
        if end > 0.0 {
            self.supply_plan.plot = PlotState::new(end);
            self.supply_plan.sel = t;
            self.supply_plan.open = true;
            self.wave_mode = WaveMode::SupplyPlan;
        }
    }

    pub(super) fn panel_supply_plan(&mut self, ui: &mut egui::Ui) {
        let sources = self.settle_sources();
        ui.horizontal(|ui| {
            ui.label(i18n::tr("入力"));
            let mut s = self.plan_source().unwrap_or_default();
            egui::ComboBox::from_id_salt("plan_source")
                .width(48.0)
                .selected_text(s.as_str())
                .show_ui(ui, |ui| {
                    for r in &sources {
                        ui.selectable_value(&mut s, r.clone(), r);
                    }
                })
                .response
                .on_hover_text(i18n::tr("電圧を変える電源"));
            self.supply_plan.source = s;
            ui.add(egui::TextEdit::singleline(&mut self.supply_plan.volts).desired_width(90.0).hint_text(i18n::tr("例: 9,12,24")))
                .on_hover_text(i18n::tr("入力の電圧 (V)。いちばん低い・ふつう・いちばん高い、の 3 つを入れるのが目安です。空なら回路図の値だけで回します"));
            ui.label("V");
        });
        ui.horizontal(|ui| {
            ui.label(i18n::tr("負荷"));
            let mut load = self.supply_plan.load.clone();
            egui::ComboBox::from_id_salt("plan_load")
                .width(64.0)
                .selected_text(if load.is_empty() { i18n::tr("自動") } else { load.as_str() })
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut load, String::new(), i18n::tr("自動"));
                    for r in self.sim_circuit().map(|c| load_candidates(&c)).unwrap_or_default() {
                        ui.selectable_value(&mut load, r.clone(), r);
                    }
                })
                .response
                .on_hover_text(i18n::tr("電流を変える負荷 (出力と GND の間の抵抗か電流源)"));
            self.supply_plan.load = load;
            ui.label(i18n::tr("全負荷"));
            ui.add(egui::TextEdit::singleline(&mut self.supply_plan.full).desired_width(40.0).hint_text(i18n::tr("自動"))).on_hover_text(i18n::tr("この電源から取り出したい、いちばん大きい電流 (A)。空なら回路図の負荷の電流です。1/10・半分・全部の 3 つで測ります"));
            ui.label("A");
            ui.label(i18n::tr("刻み"));
            ui.add(egui::TextEdit::singleline(&mut self.supply_plan.tstep).desired_width(36.0)).on_hover_text(i18n::tr("計算の刻みの最大 (秒)。スイッチングの 1 周期の 1/40 くらい。500 kHz なら 50n"));
        });
        egui::CollapsingHeader::new(i18n::tr("合格の範囲")).id_salt("plan_limits").show(ui, |ui| {
            egui::Grid::new("plan_limits_grid").num_columns(3).spacing([8.0, 3.0]).show(ui, |ui| {
                let rows = [
                    ("出力の電圧", "V", "決めた出力の電圧。空なら、真ん中の入力・全負荷で測った値を基準にします"),
                    ("出力のずれ", "±%", "平均の電圧が、ここまでずれてよい"),
                    ("リップル", "%", "出力の揺れ (山から谷まで) の、出力の電圧に対する割合"),
                    ("効率の下限", "%", "全負荷での効率。空なら合否を出しません"),
                    ("起動の行き過ぎ", "%", "起動で、出力がここまで超えてよい"),
                    ("急変の落ち込み・跳ね上がり", "%", "負荷や入力が急に変わったときの、出力の動き"),
                    ("戻る時間", "s", "負荷が急に変わってから、1% 以内に戻るまで (例: 500u)"),
                ];
                for ((label, unit, tip), text) in rows.iter().zip(&mut self.supply_plan.limits) {
                    ui.label(i18n::tr_dyn(label));
                    ui.add(egui::TextEdit::singleline(text).desired_width(52.0)).on_hover_text(i18n::tr_dyn(tip));
                    ui.label(*unit);
                    ui.end_row();
                }
            });
        });
        let mut run = false;
        ui.horizontal(|ui| {
            ui.checkbox(&mut self.supply_plan.short, i18n::tr("短絡も試す")).on_hover_text(i18n::tr("出力を 20mΩ で 200µs 短絡し、外して戻るかを見ます。保護の動き方は IC によって違い、モデルに入っていないことがあるので、参考の値です"));
            run = crate::widgets::primary_button(ui, None, "まとめて試す").on_hover_text(i18n::tr("入力の電圧ごとに、起動・3 つの負荷・負荷の急変・入力の急変・短絡を続けて解き、合否の表にします。数十秒〜数分かかります (止める: Esc)")).clicked();
            crate::icons::help(ui, "電源を作ったら、ふつうの負荷で電圧が出ただけでは足りません。入力が低い・高いとき、負荷が急に変わったとき、出力がショートしたときも大丈夫かを、1 回で調べます。合格の範囲は、あとから変えても計算し直しません。行の名前を押すと、その試験の出力の波形が出ます。温度・部品のばらつきは入っていません");
        });
        if run {
            self.run_supply_plan(true);
        }
        self.supply_plan_result(ui);
    }

    fn supply_plan_result(&mut self, ui: &mut egui::Ui) {
        let Some((sig, result)) = &self.supply_plan.result else { return };
        let r = match result {
            Ok(r) => r,
            Err(e) => {
                ui.colored_label(crate::theme::error(), i18n::tr_dyn(e));
                return;
            }
        };
        ui.separator();
        if *sig != self.signature() {
            ui.label(egui::RichText::new(i18n::tr("測ったあとで回路が変わりました")).small().color(crate::theme::warn()));
        }
        let limits = self.supply_plan.limits();
        let bad = r.failures(&limits);
        let text = if bad == 0 { i18n::tr("✓ 全部合格").to_string() } else { i18n::trf!("× 不合格が {bad} 個") };
        ui.label(egui::RichText::new(text).strong().color(if bad == 0 { crate::theme::ok() } else { crate::theme::error() }));
        ui.label(egui::RichText::new(i18n::trf!("出力 {} {} (負荷 {}、全負荷 {})", r.net, eng(r.nominal(&limits), "V"), r.load, eng(r.full, "A"))).small());
        let mut pick = None;
        egui::ScrollArea::horizontal().id_salt("plan_scroll").show(ui, |ui| {
            egui::Grid::new("plan_table").num_columns(2 + r.runs.len()).striped(true).spacing([7.0, 3.0]).show(ui, |ui| {
                ui.label(egui::RichText::new(i18n::tr("試験")).strong());
                for (k, x) in r.runs.iter().enumerate() {
                    ui.label(egui::RichText::new(format!("{}V", format_value(x.vin))).strong().color(plot::series(k))).on_hover_text(i18n::tr("入力の電圧。波形の色と同じです"));
                }
                ui.label(egui::RichText::new(i18n::tr("範囲")).strong());
                ui.end_row();
                for row in r.table(&limits) {
                    let has_wave = r.runs.iter().any(|x| wave_of(x, row.test).is_some());
                    let on = self.supply_plan.open && self.supply_plan.sel == row.test;
                    let label = i18n::tr_dyn(row.test.label());
                    let tip = i18n::tr_dyn(row.test.help());
                    if has_wave {
                        if ui.selectable_label(on, label).on_hover_text(tip).clicked() {
                            pick = Some(row.test);
                        }
                    } else {
                        ui.label(label).on_hover_text(tip);
                    }
                    for c in &row.cells {
                        let Some(c) = c else {
                            ui.label("—");
                            continue;
                        };
                        let text = cell_text(c);
                        let text = match c.pass {
                            Some(true) => egui::RichText::new(format!("✓ {text}")).color(crate::theme::ok()),
                            Some(false) => egui::RichText::new(format!("× {text}")).color(crate::theme::error()),
                            None => egui::RichText::new(text),
                        };
                        let l = ui.label(text);
                        if !c.at.is_empty() {
                            l.on_hover_text(i18n::tr_dyn(&c.at));
                        }
                    }
                    ui.label(egui::RichText::new(if row.limit.is_empty() { i18n::tr("参考").to_string() } else { i18n::tr_dyn(&row.limit) }).small().weak());
                    ui.end_row();
                }
            });
        });
        for x in &r.runs {
            for (t, e) in &x.errors {
                ui.label(egui::RichText::new(i18n::trf!("入力 {} の「{}」から先は解けませんでした: {}", eng(x.vin, "V"), i18n::tr_dyn(t.label()), i18n::tr_dyn(e))).small().color(crate::theme::error()));
            }
        }
        if let Some(t) = pick {
            self.show_plan_wave(t);
        }
    }

    pub(super) fn supply_plan_wave_panel(&mut self, ui: &mut egui::Ui) {
        let Some((_, Ok(r))) = &self.supply_plan.result else { return };
        let t = self.supply_plan.sel;
        let mut close = false;
        ui.horizontal(|ui| {
            crate::widgets::heading_inline(ui, i18n::trf!("{}: 出力 {}", i18n::tr_dyn(t.label()), r.net)).on_hover_text(i18n::tr_dyn(t.help()));
            if crate::widgets::close_x(ui, "検証プランの波形") {
                close = true;
            }
            plot::help_button(ui);
            for (k, x) in r.runs.iter().enumerate().filter(|(_, x)| wave_of(x, t).is_some()) {
                ui.label(egui::RichText::new(i18n::trf!("■ 入力 {}", eng(x.vin, "V"))).color(plot::series(k)));
            }
            ui.small(i18n::tr("時間 0 = 変わった瞬間"));
        });
        let names: Vec<String> = r.runs.iter().map(|x| i18n::trf!("入力 {}", eng(x.vin, "V"))).collect();
        let traces: Vec<Trace> = r.runs.iter().zip(&names).enumerate().filter_map(|(k, (x, n))| wave_of(x, t).map(|m| Trace { name: n, color: plot::series(k), t: &m.wave.t, v: &m.wave.v, dots: false })).collect();
        let style = Style { unit: "V", x_unit: "s", x_name: "t", plain_y: false, db_ref: None };
        let (rect, _) = ui.allocate_exact_size(ui.available_size(), Sense::hover());
        plot::draw_group(ui, rect, egui::Id::new("plan_plot"), &traces, &mut self.supply_plan.plot, 0, &style, true);
        if close {
            self.supply_plan.open = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plan_is_judged_as_the_limits_move_and_drawn() {
        let mut e = SchEditor::default();
        let start = Move { after: 5.0, high: 5.4, settled: true, recovery: 1e-3, wave: sim_core::settle::Seen { t: vec![0.0, 1e-3, 2e-3], v: vec![0.0, 5.4, 5.0], coil: vec![0.0; 3] }, ..Default::default() };
        let r = PlanReport { load: "I1".into(), net: "OUT".into(), full: 1.0, runs: vec![PlanRun { vin: 12.0, start: Some(start), ..Default::default() }] };
        e.supply_plan.result = Some((e.signature(), Ok(r)));
        e.show_plan_wave(PlanTest::Overshoot);
        assert!(e.has_wave());
        let bad = |e: &SchEditor| e.supply_plan.result.as_ref().unwrap().1.as_ref().unwrap().failures(&e.supply_plan.limits());
        assert_eq!(bad(&e), 1);
        e.supply_plan.limits[4] = "10".into();
        assert_eq!(bad(&e), 0);
        let ctx = egui::Context::default();
        let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 900.0))), ..Default::default() };
        let mut out = ctx.run_ui(input, |ui| {
            e.panel_supply_plan(ui);
            e.supply_plan_wave_panel(ui);
        });
        out.textures_delta.clear();
        // nothing to vary: said, not solved
        e.run_supply_plan(false);
        assert!(e.status.contains("入力の電源") && !e.has_wave(), "{}", e.status);
    }
}
