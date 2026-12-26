//! The schematic's sections of the design report (`crate::report`): the sheets, the parts, the checks and every analysis with a result.
//! The usual ones (DC, transient, AC, the supply's efficiency and plan, the SOA) are written as tables and graphs of their own; the others
//! as the picture their viewer shows.

use super::*;
use crate::report::chart::{color, Axis, Chart, Line};
use crate::report::{escape, judged, list, paragraph, table, Section};
use sim_core::supplyplan::PlanTest;
use sim_core::{evaluate_spec, evaluate_worst_spec, RatingLevel, SpecEval, SpecInputs};

/// The size the viewers' pictures are drawn at.
const PICTURE: Vec2 = Vec2::new(1000.0, 380.0);

fn axis(label: &str, unit: &str, log: bool, plain: bool) -> Axis {
    Axis { label: label.into(), unit: unit.into(), log, plain }
}

fn zip(x: &[f64], y: impl IntoIterator<Item = f64>) -> Vec<[f64; 2]> {
    x.iter().copied().zip(y).map(|(x, y)| [x, y]).collect()
}

/// Findings, the ones over a limit first.
fn findings(items: impl Iterator<Item = (RatingLevel, String)>) -> String {
    let mut v: Vec<(RatingLevel, String)> = items.collect();
    v.sort_by_key(|(l, _)| *l != RatingLevel::Over);
    let rows: Vec<String> = v.iter().map(|(l, m)| if *l == RatingLevel::Over { judged(Some(false), &i18n::tr_dyn(m)) } else { escape(&i18n::tr_dyn(m)) }).collect();
    if rows.is_empty() { String::new() } else { format!("<h3>{}</h3>{}", escape(i18n::tr("定格の指摘")), list(&rows)) }
}

impl SchEditor {
    /// The sections there is something for.
    pub(crate) fn report_sections(&mut self) -> Vec<Section> {
        let now = self.signature();
        let mut out: Vec<Section> = vec![];
        let mut add = |key: &'static str, title: &str, html: Option<String>, sig: Option<&String>| {
            if let Some(html) = html.filter(|h| !h.is_empty()) {
                out.push(Section { key, title: title.to_string(), html, stale: sig.is_some_and(|s| *s != now) });
            }
        };
        if self.sch.components.is_empty() && self.sch.sheet_count() <= 1 {
            return out;
        }
        add("schematic", i18n::tr("回路図"), Some(self.report_sheets()), None);
        add("spec", i18n::tr("目標と合否"), self.report_specs(), None);
        add("checks", i18n::tr("回路図の点検 (ERC)"), Some(self.report_erc()), None);
        add("dc", i18n::tr("DC動作点"), self.report_dc(), self.dc.as_ref().map(|v| &v.signature));
        add("tran", i18n::tr("過渡解析"), self.report_tran(), self.tran.as_ref().map(|v| &v.signature));
        add("ac", i18n::tr("AC解析"), self.report_ac(), self.ac.as_ref().map(|v| &v.signature));
        add("settle", i18n::tr("電源の効率と損失"), self.settle.report().map(|r| r.0), self.settle.report().map(|r| r.1));
        add("supplyplan", i18n::tr("電源の検証プラン"), self.report_plan(), self.supply_plan.report().map(|r| r.1));
        add("soa", i18n::tr("安全動作領域 (SOA)"), self.report_soa(), self.soa.report().map(|r| r.1));
        let others = [
            ("sweep", "DCスイープ", WaveMode::Sweep),
            ("param", "パラメータスイープ", WaveMode::Param),
            ("noise", "ノイズ解析", WaveMode::Noise),
            ("impedance", "インピーダンス", WaveMode::Impedance),
            ("rootlocus", "根軌跡", WaveMode::Locus),
            ("mc", "ばらつき", WaveMode::Mc),
            ("sens", "感度", WaveMode::Sens),
            ("fault", "故障の比較", WaveMode::Fault),
            ("inrush", "突入電流", WaveMode::Inrush),
            ("filterres", "フィルタの共振", WaveMode::FilterRes),
            ("antires", "バイパスコンデンサの反共振", WaveMode::Antires),
            ("heattran", "温度の時間変化", WaveMode::HeatTran),
        ];
        for (key, title, mode) in others {
            add(key, i18n::tr(title), self.viewer_picture(mode), None);
        }
        add("parts", i18n::tr("部品表"), self.report_parts(), None);
        out
    }

    /// Every sheet as a picture; the voltages of the last DC run are on the shown one.
    fn report_sheets(&mut self) -> String {
        let (shown, n) = (self.sch.active_sheet, self.sch.sheet_count());
        let saved = (self.selected.take(), std::mem::take(&mut self.multi));
        let mut html = String::new();
        for k in 0..n {
            // (the drawing is put back below: no step of the undo history comes of it)
            if k != self.sch.active_sheet && !self.sch.switch_sheet(k) {
                continue;
            }
            let Some(svg) = self.sheet_svg() else { continue };
            if n > 1 {
                html += &format!("<h3>{}</h3>", escape(&self.sch.sheet_name(k)));
            }
            html += &format!("<figure>{svg}</figure>");
        }
        if self.sch.active_sheet != shown {
            self.sch.switch_sheet(shown);
        }
        (self.selected, self.multi) = saved;
        html
    }

    fn report_parts(&self) -> Option<String> {
        let rows = sch_core::system::system_bom(&[("", &self.sch)], &[1]);
        let cells: Vec<Vec<String>> = rows
            .iter()
            .map(|r| {
                let refs: Vec<&str> = r.per_board.iter().flat_map(|(_, v)| v.iter().map(String::as_str)).collect();
                vec![escape(&refs.join(", ")), escape(&i18n::tr_dyn(&r.part)), escape(&r.value), escape(&r.footprint), r.total.to_string()]
            })
            .collect();
        (!cells.is_empty()).then(|| table(&[i18n::tr("部品番号"), i18n::tr("部品"), i18n::tr("値"), i18n::tr("フットプリント"), i18n::tr("数")], &cells))
    }

    fn report_erc(&self) -> String {
        let mut p = erc(&self.sch);
        p.extend(self.conversion_problems());
        let count = |s: Severity| p.iter().filter(|p| p.severity == s).count();
        let (errors, warnings) = (count(Severity::Error), count(Severity::Warning));
        let head = i18n::trf!("エラー {errors} 件、注意 {warnings} 件");
        let rows: Vec<String> = p.iter().filter(|p| p.severity != Severity::Info).map(|p| if p.severity == Severity::Error { judged(Some(false), &i18n::tr_dyn(&p.message)) } else { escape(&i18n::tr_dyn(&p.message)) }).collect();
        format!("<p>{}</p>{}", judged(Some(errors == 0), &head), if rows.is_empty() { String::new() } else { list(&rows) })
    }

    fn report_specs(&mut self) -> Option<String> {
        if self.spec_rows() == 0 {
            return None;
        }
        let specs = self.all_specs();
        let worst: Vec<Option<Result<sim_core::WorstCase, String>>> = specs.iter().map(|s| s.kind.is_worst().then(|| self.worst_for_spec(s.kind, &s.target))).collect();
        let inputs = SpecInputs { dc: self.dc.as_ref().and_then(|v| v.outcome.as_ref().ok()), tran: self.tran.as_ref().and_then(|v| v.outcome.as_ref().ok()), ac: self.ac.as_ref().and_then(|v| v.outcome.as_ref().ok()) };
        let rows: Vec<Vec<String>> = specs
            .iter()
            .zip(worst)
            .map(|(s, w)| {
                let e = match w {
                    None => evaluate_spec(s, &inputs),
                    Some(Ok(w)) => evaluate_worst_spec(s, &w),
                    Some(Err(note)) => SpecEval { value: None, pass: None, note },
                };
                let unit = s.kind.unit();
                let end = |v: Option<f64>| v.map_or(String::new(), |v| format!("{}{unit}", format_value(v)));
                let value = e.value.map_or("—".into(), |v| eng(v, unit));
                vec![escape(i18n::tr(s.kind.label())), escape(&s.target), escape(&format!("{} 〜 {}", end(s.lo), end(s.hi))), judged(e.pass, &value), escape(&i18n::tr_dyn(&e.note))]
            })
            .collect();
        Some(table(&[i18n::tr("項目"), i18n::tr("測る所"), i18n::tr("範囲"), i18n::tr("値"), i18n::tr("メモ")], &rows))
    }

    fn report_dc(&self) -> Option<String> {
        let r = self.dc.as_ref()?.outcome.as_ref().ok()?;
        let rows: Vec<Vec<String>> = r.voltages.iter().filter(|(n, _)| !n.contains('.') && n != "GND" && n != "0").map(|(n, v)| vec![escape(n), escape(&eng(if v.abs() < 1e-9 { 0.0 } else { *v }, "V"))]).collect();
        let issues = sim_core::check_ratings(&self.with_library_ratings(), r);
        Some(format!("{}{}", table(&[i18n::tr("ネット"), i18n::tr("電圧")], &rows), findings(issues.into_iter().map(|i| (i.level, i.message)))))
    }

    fn report_tran(&self) -> Option<String> {
        let v = self.tran.as_ref()?;
        let r = v.outcome.as_ref().ok()?;
        let mut html = String::new();
        let mut units: Vec<&str> = vec![];
        for s in r.signals.iter().filter(|s| v.selected.contains(&s.name)) {
            if !units.contains(&s.unit) {
                units.push(s.unit);
            }
        }
        for unit in units {
            let picked = r.signals.iter().filter(|s| s.unit == unit && v.selected.contains(&s.name));
            let lines = picked.enumerate().map(|(k, s)| Line { name: s.name.clone(), pts: zip(&r.time, s.values.iter().copied()), color: color(k).into(), dots: false }).collect();
            html += &Chart { x: axis(i18n::tr("時間"), "s", false, false), y: axis("", unit, false, false), lines, marks: vec![] }.svg();
        }
        html += &findings(v.peaks.iter().map(|p| (p.level, p.message.clone())));
        Some(html)
    }

    fn report_ac(&self) -> Option<String> {
        let v = self.ac.as_ref()?;
        let r = v.outcome.as_ref().ok()?;
        let picked: Vec<&sim_core::AcSignal> = r.signals.iter().filter(|s| v.selected.contains(&s.name)).collect();
        let chart = |unit: &str, label: &str, f: &dyn Fn(&sim_core::AcSignal) -> Vec<f64>| {
            let lines = picked.iter().enumerate().map(|(k, s)| Line { name: s.name.clone(), pts: zip(&r.freq, f(s)), color: color(k).into(), dots: false }).collect();
            format!("<h3>{}</h3>{}", escape(label), Chart { x: axis(i18n::tr("周波数"), "Hz", true, false), y: axis("", unit, false, true), lines, marks: vec![] }.svg())
        };
        let mut html = chart("dB", i18n::tr("大きさ"), &|s| s.mag().iter().map(|m| 20.0 * m.max(1e-15).log10()).collect());
        html += &chart("°", i18n::tr("位相"), &|s| s.phase_deg());
        if !v.notes.is_empty() {
            html += &list(&v.notes.iter().map(|n| escape(&i18n::tr_dyn(n))).collect::<Vec<_>>());
        }
        Some(html)
    }

    fn report_plan(&self) -> Option<String> {
        let (r, _) = self.supply_plan.report()?;
        let limits = self.supply_plan.limits();
        let bad = r.failures(&limits);
        let head = if bad == 0 { i18n::tr("全部合格").to_string() } else { i18n::trf!("不合格が {bad} 個") };
        let mut titles = vec![i18n::tr("試験").to_string()];
        titles.extend(r.runs.iter().map(|x| i18n::trf!("入力 {}", eng(x.vin, "V"))));
        titles.push(i18n::tr("範囲").to_string());
        let rows: Vec<Vec<String>> = r
            .table(&limits)
            .iter()
            .map(|row| {
                let mut cells = vec![escape(&i18n::tr_dyn(row.test.label()))];
                cells.extend(row.cells.iter().map(|c| c.as_ref().map_or("—".into(), |c| judged(c.pass, &supply_plan_ui::cell_text(c)))));
                cells.push(escape(if row.limit.is_empty() { i18n::tr("参考") } else { &row.limit }));
                cells
            })
            .collect();
        let mut html = format!("<p>{}</p>{}", judged(Some(bad == 0), &head), paragraph(&i18n::trf!("出力 {} {} (負荷 {}、全負荷 {})", r.net, eng(r.nominal(&limits), "V"), r.load, eng(r.full, "A"))));
        html += &table(&titles.iter().map(String::as_str).collect::<Vec<_>>(), &rows);
        for t in [PlanTest::Overshoot, PlanTest::LoadUp, PlanTest::LoadDown] {
            let waves = r.runs.iter().enumerate().filter_map(|(k, x)| supply_plan_ui::wave_of(x, t).map(|m| (k, x, m)));
            let lines: Vec<Line> = waves.map(|(k, x, m)| Line { name: i18n::trf!("入力 {}", eng(x.vin, "V")), pts: zip(&m.wave.t, m.wave.v.iter().copied()), color: color(k).into(), dots: false }).collect();
            if !lines.is_empty() {
                let label = if t == PlanTest::Overshoot { i18n::tr("起動").to_string() } else { i18n::tr_dyn(t.label()).to_string() };
                html += &format!("<h3>{}</h3>{}", escape(&label), Chart { x: axis(i18n::tr("時間"), "s", false, false), y: axis("", "V", false, false), lines, marks: vec![] }.svg());
            }
        }
        Some(html)
    }

    fn report_soa(&self) -> Option<String> {
        let (r, _) = self.soa.report()?;
        let mut html = String::new();
        for p in &r.parts {
            html += &format!("<h3>{}</h3><p>{}</p>", escape(&p.refdes), judged(Some(p.used() <= 1.0), &i18n::tr_dyn(&p.message())));
            let mut lines: Vec<Line> = p
                .rating
                .curves
                .iter()
                .enumerate()
                .map(|(k, c)| {
                    let (a, b) = (c.points.first().map_or(1.0, |q| q[0]), c.points.last().map_or(10.0, |q| q[0]));
                    // from a third of the corner's voltage on: the ceiling or the same power
                    let mut volts: Vec<f64> = (0..20).map(|n| a / 3.0 * 3f64.powf(n as f64 / 20.0)).collect();
                    volts.extend(c.points.iter().map(|q| q[0]).filter(|v| *v <= b));
                    Line { name: soa_ui::line_name(c.t), pts: volts.iter().map(|v| [*v, p.derate * p.rating.amps(c, *v)]).collect(), color: color(k).into(), dots: false }
                })
                .collect();
            let least = lines.iter().flat_map(|l| &l.pts).fold([f64::MAX; 2], |m, q| [m[0].min(q[0]), m[1].min(q[1])]);
            let path: Vec<[f64; 2]> = p.path.iter().filter(|q| q[0] >= least[0] && q[1] >= least[1]).copied().collect();
            if !path.is_empty() {
                lines.push(Line { name: i18n::tr("計算した動き").into(), pts: path, color: "#111".into(), dots: false });
            }
            let marks = p.worst.iter().map(|w| ([w.v, w.i], "#cf222e".to_string())).collect();
            html += &Chart { x: axis(p.what, "V", true, false), y: axis("", "A", true, false), lines, marks }.svg();
            if !p.rating.from.is_empty() {
                html += &paragraph(&p.rating.from);
            }
        }
        if !r.without.is_empty() {
            html += &paragraph(&i18n::trf!("図のデータが無い部品: {}", r.without.join("、")));
        }
        Some(html)
    }

    /// What the waveform viewer shows for `mode`, as a picture; none when there is nothing.
    fn viewer_picture(&mut self, mode: WaveMode) -> Option<String> {
        let saved = std::mem::replace(&mut self.wave_mode, mode);
        let shapes = self.has_wave().then(|| {
            let ctx = egui::Context::default();
            crate::startup::install_japanese_font(&ctx);
            ctx.run_ui(egui::RawInput::default(), |_| {}).textures_delta.clear();
            let input = || egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, PICTURE)), ..Default::default() };
            // (twice: the first pass measures)
            ctx.run_ui(input(), |ui| self.wave_panel(ui)).textures_delta.clear();
            let mut out = ctx.run_ui(input(), |ui| self.wave_panel(ui));
            out.textures_delta.clear();
            out.shapes
        });
        self.wave_mode = saved;
        shapes.map(|s| format!("<figure>{}</figure>", svg::shapes_to_svg(&s, Color32::from_gray(27))))
    }
}
