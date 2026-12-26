//! "値を自動で合わせる" (V1): the goals of the spec table, up to five parts that may move, and the values that meet the goals
//! (`sim_core::valuefit`), rounded to what can be bought. Nothing changes in the drawing until "回路図に入れる".

use super::*;
use sim_core::valuefit::{fit_values, movable, FitPart, FitSettings, Series, ValueFit, MAX_PARTS};
use sim_core::{Spec, SpecEval};

/// A part that may move, its range as typed.
#[derive(Clone, Debug, PartialEq)]
struct Row {
    part: String,
    lo: String,
    hi: String,
}

pub(crate) struct ValueFitUi {
    rows: Vec<Row>,
    series: Series,
    /// The answer, with the signature of the circuit it was worked out for.
    pub(super) result: Option<(String, Result<ValueFit, String>)>,
    /// The values the parts had before "回路図に入れる" are in the undo history; this only says it was pressed.
    pub(super) applied: bool,
}

impl Default for ValueFitUi {
    fn default() -> Self {
        Self { rows: vec![], series: Series::E24, result: None, applied: false }
    }
}

impl ValueFitUi {
    pub fn has_result(&self) -> bool {
        self.result.is_some()
    }
}

impl SchEditor {
    /// Adds a part with a range of 1/10 to 10 times its value.
    fn value_fit_add(&mut self, refdes: &str) {
        let Some(c) = self.sch.components.iter().find(|c| c.refdes.eq_ignore_ascii_case(refdes.trim())) else { return };
        let Some(v) = movable(c) else { return };
        if self.value_fit.rows.len() < MAX_PARTS && !self.value_fit.rows.iter().any(|r| r.part == c.refdes) {
            self.value_fit.rows.push(Row { part: c.refdes.clone(), lo: format_value(v / 10.0), hi: format_value(v * 10.0) });
        }
    }

    /// The command line's run: these parts, on this thread.
    pub fn run_value_fit_of(&mut self, parts: &str) {
        self.value_fit.rows.clear();
        for r in parts.split(',') {
            self.value_fit_add(r);
        }
        self.value_fit_job(false);
    }

    fn value_fit_settings(&self) -> Result<FitSettings, String> {
        let mut parts = vec![];
        for r in &self.value_fit.rows {
            let (Some(lo), Some(hi)) = (parse_value(&r.lo), parse_value(&r.hi)) else {
                return Err(format!("{} の範囲「{} 〜 {}」を数値で入れてください (例: 1k 〜 100k)", r.part, r.lo, r.hi));
            };
            parts.push(FitPart { refdes: r.part.clone(), lo, hi, series: self.value_fit.series });
        }
        let goals: Vec<Spec> = self.spec_goals();
        let (tstop, tstep) = self.tran_times().ok_or("過渡解析の終了時間を数値で入れてください")?;
        let (Some(fstart), Some(fstop), Some(ppd)) = (parse_value(&self.ac_fstart), parse_value(&self.ac_fstop), parse_value(&self.ac_ppd)) else {
            return Err("AC解析の周波数と点数を数値で入れてください".into());
        };
        let pct = |t: &str| variation::percent(t).unwrap_or(0.0);
        Ok(FitSettings {
            parts,
            goals,
            tran: TranSettings { tstop, tstep, uic: self.tran_uic },
            ac: AcSettings { fstart, fstop, sweep: AcSweep::Decade(ppd.max(5.0) as usize) },
            tol: [pct(&self.mc_in.tol_r), pct(&self.mc_in.tol_c), pct(&self.mc_in.tol_l), pct(&self.mc_in.tol_v)],
        })
    }

    fn value_fit_job(&mut self, background: bool) {
        let sig = self.signature();
        let settings = self.value_fit_settings();
        let temp = self.sim_temp();
        let (sch, wiring, couplings, cond) = (self.sch.clone(), self.wiring.clone(), self.couplings.clone(), self.bench.cond.active());
        let compute = move || {
            let (s, temp) = (settings?, temp?);
            let build = |x: &Schematic| -> Result<Circuit, String> {
                let c = sim_core::from_schematic_with_layout(x, &wiring, &couplings).map_err(|e| e.first().map(|e| e.to_string()).unwrap_or_default())?;
                let c = match &cond {
                    Some(k) => k.apply(c, x).0,
                    None => c,
                };
                Ok(c.at_temperature(temp))
            };
            fit_values(&sch, &s, &build)
        };
        self.run_job(background, "部品の値", compute, move |s, r| {
            s.status = match &r {
                Ok(f) if f.rounded_ok() => format!("値が見つかりました ({} 回解析)。「回路図に入れる」で反映できます", f.runs),
                Ok(f) => format!("目標を全部は満たせませんでした ({} 回解析)", f.runs),
                Err(e) => format!("値を合わせられませんでした: {e}"),
            };
            s.value_fit.applied = false;
            s.value_fit.result = Some((sig, r));
            s.mark_made("valuefit");
        });
    }

    /// Puts the found values into the drawing (one step of the undo history).
    fn value_fit_apply(&mut self) {
        let Some((_, Ok(f))) = &self.value_fit.result else { return };
        let mut words = vec![];
        for p in f.parts.clone() {
            if let Some(c) = self.sch.components.iter_mut().find(|c| c.refdes == p.refdes) {
                c.value = sim_core::with_number(&c.value, p.rounded);
                words.push(format!("{} = {}", c.refdes, c.value));
            }
        }
        self.value_fit.applied = true;
        self.status = format!("回路図に入れました: {} (Ctrl+Z で戻せます)", words.join("、"));
    }

    pub(super) fn panel_value_fit(&mut self, ui: &mut egui::Ui) {
        // 1. the goals: the spec table's rows with a range
        let goals = self.spec_goals();
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new(i18n::trf!("目標 ({})", goals.len())).strong());
            if ui.small_button(i18n::tr("目標を書く")).on_hover_text(i18n::tr("「スペック」の表を開きます。測る所と、下限・上限を書きます。両方書くと、真ん中を狙います")).clicked() {
                self.show_analysis_section("spec");
            }
            crate::icons::help(ui, "目標はスペックの表のものを使います。動かす部品は、目標に効くものを選びます (どれが効くかは「温度とばらつき」の「感度」で分かります)。目標が 1 つなら部品も 1 つ、2 つなら 2 つが目安です。過渡解析の目標があると、解析を数十〜数百回くり返すので時間がかかります。先に過渡解析の終了時間を短くしておきましょう");
        });
        for g in &goals {
            let edge = |v: Option<f64>| v.map_or(String::new(), |v| eng(v, g.kind.unit()));
            ui.label(egui::RichText::new(format!("  {} {}: {} 〜 {}", i18n::tr(g.kind.label()), g.target, edge(g.lo), edge(g.hi))).small());
        }
        // 2. the parts that may move
        let choices: Vec<(String, String)> = self.sch.components.iter().filter(|c| movable(c).is_some()).filter(|c| !self.value_fit.rows.iter().any(|r| r.part == c.refdes)).map(|c| (c.refdes.clone(), c.value.clone())).collect();
        let full = self.value_fit.rows.len() >= MAX_PARTS;
        let mut add = None;
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new(i18n::tr("動かす部品")).strong());
            if !full {
                egui::ComboBox::from_id_salt("value_fit_add")
                    .width(90.0)
                    .selected_text(i18n::tr("＋ 部品を足す"))
                    .show_ui(ui, |ui| {
                        for (r, v) in &choices {
                            if ui.selectable_label(false, format!("{r} ({v})")).clicked() {
                                add = Some(r.clone());
                            }
                        }
                    })
                    .response
                    .on_hover_text(i18n::trf!("値を動かしてよい部品 (抵抗・コンデンサ・コイル・直流の電源)。{MAX_PARTS} 個まで。範囲には今の値の 1/10 〜 10 倍が入ります"));
            }
            if let Some(Sel::Comp(i)) = self.selected
                && let Some(c) = self.sch.components.get(i)
                && choices.iter().any(|(r, _)| *r == c.refdes)
                && !full
                && ui.small_button(i18n::tr("選択中の部品")).on_hover_text(i18n::tr("回路図で選んでいる部品を足します")).clicked()
            {
                add = Some(c.refdes.clone());
            }
        });
        if let Some(r) = add {
            self.value_fit_add(&r);
        }
        let mut remove = None;
        for (i, r) in self.value_fit.rows.iter_mut().enumerate() {
            ui.horizontal(|ui| {
                ui.label(format!("  {}", r.part));
                ui.add(egui::TextEdit::singleline(&mut r.lo).desired_width(48.0)).on_hover_text(i18n::tr("ここより小さくはしません (例: 1k)。流してよい電流や、手持ちの部品で決めます"));
                ui.label("〜");
                ui.add(egui::TextEdit::singleline(&mut r.hi).desired_width(48.0)).on_hover_text(i18n::tr("ここより大きくはしません (例: 100k)"));
                if ui.small_button("🗑").on_hover_text(i18n::tr("この部品は動かさない")).clicked() {
                    remove = Some(i);
                }
            });
        }
        if let Some(i) = remove {
            self.value_fit.rows.remove(i);
        }
        // 3. the run
        let why = if goals.is_empty() {
            Some("先に「目標を書く」で、測る所と範囲を 1 つ以上書いてください")
        } else if self.value_fit.rows.is_empty() {
            Some("動かす部品を足してください")
        } else {
            None
        };
        let mut run = false;
        ui.horizontal(|ui| {
            ui.label(i18n::tr("丸める先"));
            egui::ComboBox::from_id_salt("value_fit_series").width(56.0).selected_text(self.value_fit.series.label()).show_ui(ui, |ui| {
                for s in Series::ALL {
                    ui.selectable_value(&mut self.value_fit.series, s, s.label());
                }
            })
            .response
            .on_hover_text(i18n::tr("買える値の並び。E6 はコンデンサ、E24 はふつうの抵抗、E96 は 1% の抵抗。数字は 1〜10 の間にある値の数です"));
            run = crate::widgets::primary_button(ui, why, "値を探す").on_hover_text(i18n::tr("部品の値を動かしながら解析をくり返し、目標を満たす値を探します。回路図はまだ変わりません")).clicked();
        });
        if run {
            self.value_fit_job(true);
        }
        self.value_fit_result(ui);
    }

    fn value_fit_result(&mut self, ui: &mut egui::Ui) {
        let Some((sig, result)) = &self.value_fit.result else { return };
        let f = match result {
            Ok(f) => f,
            Err(e) => {
                ui.colored_label(crate::theme::error(), i18n::tr_dyn(e));
                return;
            }
        };
        ui.separator();
        ui.label(egui::RichText::new(i18n::tr_dyn(&f.summary())).color(if f.rounded_ok() { crate::theme::ok() } else { crate::theme::warn() }));
        egui::ScrollArea::horizontal().id_salt("value_fit_scroll").show(ui, |ui| {
            egui::Grid::new("value_fit_parts").num_columns(4).striped(true).spacing([10.0, 3.0]).show(ui, |ui| {
                for (h, tip) in [("部品", ""), ("今", "回路図の値"), ("計算", "目標にいちばん合う値"), ("使う値", "買える値に丸めたもの")] {
                    ui.label(egui::RichText::new(i18n::tr_dyn(h)).strong()).on_hover_text(i18n::tr_dyn(tip));
                }
                ui.end_row();
                for p in &f.parts {
                    ui.label(&p.refdes);
                    ui.label(format_value(p.before));
                    let digits = 10f64.powf(3.0 - p.exact.log10().floor());
                    ui.label(format_value((p.exact * digits).round() / digits));
                    ui.label(egui::RichText::new(format_value(p.rounded)).strong());
                    ui.end_row();
                }
            });
            egui::Grid::new("value_fit_goals").num_columns(4).striped(true).spacing([10.0, 3.0]).show(ui, |ui| {
                for h in ["目標", "今", "計算", "使う値で"] {
                    ui.label(egui::RichText::new(i18n::tr_dyn(h)).strong());
                }
                ui.end_row();
                for g in &f.goals {
                    ui.label(&g.spec.target).on_hover_text(i18n::tr(g.spec.kind.label()));
                    for e in [&g.before, &g.exact, &g.rounded] {
                        goal_cell(ui, e, g.spec.kind.unit());
                    }
                    ui.end_row();
                }
            });
        });
        let stale = *sig != self.signature();
        let why = if self.value_fit.applied {
            Some("もう入れてあります")
        } else if stale {
            Some("探したあとで回路が変わりました。もう一度「値を探す」を押してください")
        } else {
            None
        };
        if crate::widgets::unless(ui, why, egui::Button::new(i18n::tr("回路図に入れる"))).on_hover_text(i18n::tr("「使う値」を回路図の部品に入れます。Ctrl+Z で戻せます")).clicked() {
            self.value_fit_apply();
        }
    }
}

fn goal_cell(ui: &mut egui::Ui, e: &SpecEval, unit: &str) {
    let (text, color) = match (e.value, e.pass) {
        (Some(v), Some(true)) => (format!("✓ {}", eng(v, unit)), crate::theme::ok()),
        (Some(v), _) => (format!("× {}", eng(v, unit)), crate::theme::error()),
        (None, _) => ("—".to_string(), ui.visuals().weak_text_color()),
    };
    let r = ui.label(egui::RichText::new(text).color(color));
    if !e.note.is_empty() {
        r.on_hover_text(i18n::tr_dyn(&e.note));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sim_core::{evaluate_spec, SpecKind};

    #[test]
    fn the_samples_goals_are_met_and_the_values_go_into_the_drawing() {
        let mut e = SchEditor::default();
        e.load_path(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples/value_fit.schjson"));
        let before = e.sch.clone();
        e.run_value_fit_of("R1,R2,C1");
        let f = e.value_fit.result.as_ref().unwrap().1.as_ref().unwrap().clone();
        assert!(f.rounded_ok() && f.goals.iter().any(|g| g.before.pass == Some(false)), "{f:?}");
        assert_eq!(e.sch, before, "nothing moves by itself");
        let ctx = egui::Context::default();
        let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(400.0, 900.0))), ..Default::default() };
        let mut out = ctx.run_ui(input, |ui| e.panel_value_fit(ui));
        out.textures_delta.clear();
        e.value_fit_apply();
        for p in &f.parts {
            let c = e.sch.components.iter().find(|c| c.refdes == p.refdes).unwrap();
            assert!((parse_value(c.value.split_whitespace().next().unwrap()).unwrap() / p.rounded - 1.0).abs() < 1e-6, "{} {}", c.refdes, c.value);
        }
        // the table reads the same from a fresh analysis
        e.run_dc();
        let dc = e.dc.as_ref().unwrap().outcome.as_ref().unwrap();
        let g = f.goals.iter().find(|g| g.spec.kind == SpecKind::DcVoltage).unwrap();
        assert_eq!(evaluate_spec(&g.spec, &sim_core::SpecInputs { dc: Some(dc), ..Default::default() }).pass, Some(true));
    }

    #[test]
    fn without_a_goal_or_with_a_bad_range_it_says_what_to_do() {
        let mut e = SchEditor::default();
        e.load_path(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples/value_fit.schjson"));
        e.value_fit_add("R1");
        e.value_fit.rows[0].lo = "abc".into();
        e.value_fit_job(false);
        assert!(e.status.contains("範囲"), "{}", e.status);
        e.specs.clear();
        e.run_value_fit_of("R1");
        assert!(e.status.contains("目標がありません"), "{}", e.status);
    }
}
