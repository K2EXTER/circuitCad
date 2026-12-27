//! "電源の効率と損失" (V3, AA2): a switching supply solved until it has settled, then its output, ripple, efficiency and each part's loss
//! from the last periods, and the efficiency against the load current with a curve per input voltage (`sim_core::settle`).

use super::*;
use sim_core::settle::{efficiency_sweep, load_candidates, settle, EfficiencySettings, EfficiencySweep, SettleReading, SettleSettings};
use std::sync::Arc;

pub(crate) struct SettleUi {
    /// The part that is the load; empty: found from the circuit.
    load: String,
    pub(super) tstep: String,
    limit: String,
    /// The currents of the curve; empty: a tenth of the load to all of it.
    amps: String,
    /// The input source of the curve and its voltages; empty: as drawn.
    source: String,
    volts: String,
    /// The circuit an answer is for, and the answer.
    one: Option<(String, Result<SettleReading, String>)>,
    sweep: Option<(String, Result<EfficiencySweep, String>)>,
    /// The curve and point whose losses are listed.
    sel: (usize, usize),
    plot: PlotState,
    pub(super) open: bool,
    /// The run on another thread, to stop it.
    pub(super) watch: Option<Arc<sim_core::TranWatch>>,
}

impl Default for SettleUi {
    fn default() -> Self {
        Self {
            load: String::new(),
            tstep: "50n".into(),
            limit: "50m".into(),
            amps: String::new(),
            source: String::new(),
            volts: String::new(),
            one: None,
            sweep: None,
            sel: (0, 0),
            plot: PlotState::log(0.01, 10.0),
            open: false,
            watch: None,
        }
    }
}

impl SettleUi {
    pub fn has_result(&self) -> bool {
        self.one.is_some() || self.sweep.is_some()
    }
    pub fn has_curves(&self) -> bool {
        self.open && matches!(self.sweep, Some((_, Ok(_))))
    }
    /// The report's section (`crate::report`): the last reading and the efficiency curves.
    pub(super) fn report(&self) -> Option<crate::report::Body> {
        use crate::report::{chart, escape, judged, table, Body};
        let one = match &self.one {
            // (a reading that did not come out says so, unless there are curves to show)
            Some((_, Err(e))) if !matches!(self.sweep, Some((_, Ok(_)))) => return Some(Body::failed(std::slice::from_ref(e))),
            Some((_, Ok(r))) => Some(r),
            _ => None,
        };
        let sweep = match &self.sweep {
            Some((_, Err(e))) if one.is_none() => return Some(Body::failed(std::slice::from_ref(e))),
            Some((_, Ok(r))) => Some(r),
            _ => None,
        };
        if one.is_none() && sweep.is_none() {
            return None;
        }
        let mut html = String::new();
        if let Some(r) = one {
            let mut rows: Vec<Vec<String>> = vec![];
            for l in &r.loads {
                rows.push(vec![escape(&i18n::trf!("出力 {} ({})", l.net, l.part)), escape(&format!("{} × {} = {}", eng(l.volts, "V"), eng(l.amps.abs(), "A"), eng(l.watts, "W")))]);
                rows.push(vec![escape(i18n::tr("リップル")), escape(&eng(l.ripple, "Vpp"))]);
            }
            rows.extend(r.inputs.iter().map(|(p, w)| vec![escape(&i18n::trf!("入力 {p}")), escape(&eng(*w, "W"))]));
            if r.freq > 0.0 {
                rows.push(vec![escape(i18n::tr("スイッチング")), escape(&eng(r.freq, "Hz"))]);
            }
            if let Some(e) = r.efficiency {
                rows.push(vec![escape(i18n::tr("効率")), format!("{:.1} %", 100.0 * e)]);
            }
            let sum: f64 = r.losses.iter().map(|l| l.1.max(0.0)).sum();
            rows.extend(r.losses.iter().filter(|l| l.1 > 0.01 * sum).map(|(p, w)| vec![escape(&i18n::trf!("損失 {p}")), escape(&eng(*w, "W"))]));
            html += &table(&[i18n::tr("項目"), i18n::tr("値")], &rows);
            if !r.settled {
                html += &format!("<p>{}</p>", judged(Some(false), i18n::tr("時間内に落ち着きませんでした。最後の周期の値です")));
            }
        }
        if let Some(r) = sweep {
            let lines: Vec<chart::Line> = r
                .curves
                .iter()
                .enumerate()
                .map(|(k, c)| chart::Line {
                    name: c.vin.map_or(i18n::tr("効率").to_string(), |v| i18n::trf!("入力 {}", eng(v, "V"))),
                    pts: c.points.iter().filter_map(|(a, p)| p.as_ref().ok()?.efficiency.map(|e| [*a, 100.0 * e])).collect(),
                    color: chart::color(k).into(),
                    dots: true,
                })
                .collect();
            let axis = |label: &str, unit: &str, log, plain| chart::Axis { label: label.into(), unit: unit.into(), log, plain };
            html += &format!("<h3>{}</h3>{}", escape(i18n::tr("負荷の電流と効率")), chart::Chart { x: axis(&i18n::trf!("負荷 {} の電流", r.load), "A", true, false), y: axis("", "%", false, true), lines, marks: vec![] }.svg());
        }
        let body = Body::from(html);
        Some(match one {
            Some(r) if !r.settled => body.says(Some(false), i18n::tr("時間内に落ち着きませんでした").into()),
            Some(r) => match r.efficiency {
                Some(e) => body.says(None, i18n::trf!("効率 {} %", format!("{:.1}", 100.0 * e))),
                None => body,
            },
            None => body,
        })
    }

    /// Ends the run on the other thread at its next step.
    pub fn stop(&mut self) {
        if let Some(w) = self.watch.take() {
            w.stop.store(true, std::sync::atomic::Ordering::Relaxed);
        }
    }
}

/// The numbers of a text, separated by commas or spaces.
pub(super) fn numbers(text: &str, what: &str) -> Result<Vec<f64>, String> {
    text.split([',', ' ', '、', '，'])
        .filter(|t| !t.is_empty())
        .map(|t| parse_value(t).filter(|v| *v > 0.0).ok_or_else(|| format!("{what}の「{t}」を、0 より大きい数で入れてください (例: 0.1, 0.5, 1)")))
        .collect()
}

impl SchEditor {
    /// The boxes from the command line (`--settle [load]`, `--efficiency amps [source:volts]`).
    pub fn set_settle_load(&mut self, load: &str) {
        self.settle.load = load.into();
    }

    pub fn set_efficiency(&mut self, amps: &str, input: Option<&str>) {
        self.settle.amps = if amps == "-" { String::new() } else { amps.into() };
        if let Some((s, v)) = input.and_then(|t| t.split_once(':')) {
            (self.settle.source, self.settle.volts) = (s.into(), v.into());
        }
    }

    pub(super) fn settle_settings(&self) -> Result<SettleSettings, String> {
        let num = |t: &str, what: &str, eg: &str| parse_value(t).filter(|v| *v > 0.0).ok_or_else(|| format!("{what}を、0 より大きい数で入れてください (例: {eg})"));
        Ok(SettleSettings {
            tstep: num(&self.settle.tstep, "刻み", "50n")?,
            limit: num(&self.settle.limit, "最長", "50m")?,
            loads: if self.settle.load.is_empty() { vec![] } else { vec![self.settle.load.clone()] },
            ..Default::default()
        })
    }

    /// "落ち着くまで解いて測る": the settled periods go to the waveform viewer as the transient result.
    pub fn run_settle(&mut self, background: bool) {
        self.settle.stop();
        let sig = self.signature();
        let input = self.settle_settings().and_then(|s| Ok((s, self.sim_circuit().map_err(|e| e.join(" / "))?)));
        let watch = Arc::new(sim_core::TranWatch::default());
        self.settle.watch = Some(watch.clone());
        let compute = move || {
            let (s, c) = input?;
            settle(&c, &s, Some(watch)).map_err(|e| e.to_string())
        };
        self.run_job(background, "落ち着くまでの過渡解析", compute, move |s, r| {
            s.settle.watch = None;
            let one = match r {
                Ok((r, w)) => {
                    // (a circuit edited meanwhile: the waveforms would be taken for its own)
                    if sig == s.signature() {
                        s.finish_tran(w.time.last().copied().unwrap_or(1e-3), Ok(w));
                    }
                    s.status = match (r.settled, r.efficiency) {
                        (true, Some(e)) => format!("落ち着きました ({} で)。効率 {:.1} %。波形は、最後の周期です", sim_core::format_time(r.settled_at), 100.0 * e),
                        (true, None) => format!("落ち着きました ({} で)。負荷の部品が見つからないので、効率は出していません", sim_core::format_time(r.settled_at)),
                        (false, _) => "時間内に落ち着きませんでした。最後の周期の値を出しています".into(),
                    };
                    Ok(r)
                }
                Err(e) => {
                    s.status = format!("測れませんでした: {e}");
                    Err(e)
                }
            };
            s.settle.one = Some((sig, one));
            s.mark_made("settle");
        });
    }

    /// "効率の曲線": the efficiency against the load current, a curve per input voltage.
    pub fn run_efficiency(&mut self, background: bool) {
        self.settle.stop();
        let sig = self.signature();
        let settings = (|| {
            let base = self.settle_settings()?;
            let amps = numbers(&self.settle.amps, "負荷の電流")?;
            let volts = numbers(&self.settle.volts, "入力の電圧")?;
            let input = match (volts.is_empty(), self.settle_source()) {
                (true, _) => None,
                (false, Some(s)) => Some((s, volts)),
                (false, None) => return Err("入力の電圧を振る電源 (直流の電圧源) が、回路にありません".to_string()),
            };
            Ok((EfficiencySettings { base, amps, input }, self.sim_circuit().map_err(|e| e.join(" / "))?))
        })();
        let watch = Arc::new(sim_core::TranWatch::default());
        self.settle.watch = Some(watch.clone());
        let compute = move || {
            let (s, c) = settings?;
            efficiency_sweep(&c, &s, Some(watch)).map_err(|e| e.to_string())
        };
        self.run_job(background, "効率の曲線", compute, move |s, r| {
            s.settle.watch = None;
            s.settle.sel = (0, 0);
            s.settle.open = r.is_ok();
            s.status = match &r {
                Ok(r) => {
                    let amps = r.curves.iter().flat_map(|c| c.points.iter().map(|p| p.0));
                    let (lo, hi) = amps.fold((f64::MAX, f64::MIN), |(l, h), a| (l.min(a), h.max(a)));
                    s.settle.plot = PlotState::log(lo * 0.8, hi * 1.25);
                    s.settle.sel.1 = r.curves.first().map_or(0, |c| c.points.len().saturating_sub(1));
                    s.wave_mode = WaveMode::Settle;
                    match best(r) {
                        Some((_, a, e)) => format!("効率の曲線: いちばん良いのは {} のときの {:.1} %", eng(a, "A"), 100.0 * e),
                        None => "効率の曲線: 測れた点がありません".into(),
                    }
                }
                Err(e) => format!("効率の曲線を作れませんでした: {e}"),
            };
            s.settle.sweep = Some((sig, r));
            s.mark_made("curve");
        });
    }

    /// The DC sources that can be the input, the one with the highest voltage first.
    pub(super) fn settle_sources(&self) -> Vec<String> {
        let mut v: Vec<(String, f64)> = self.sch.components.iter().filter(|c| c.kind == Kind::VSource).filter_map(|c| parse_value(&c.value).map(|x| (c.refdes.clone(), x.abs()))).collect();
        v.sort_by(|a, b| b.1.total_cmp(&a.1));
        v.into_iter().map(|x| x.0).collect()
    }

    fn settle_source(&self) -> Option<String> {
        if self.settle.source.is_empty() { self.settle_sources().into_iter().next() } else { Some(self.settle.source.clone()) }
    }

    pub(super) fn panel_settle(&mut self, ui: &mut egui::Ui) {
        let (mut one, mut sweep) = (false, false);
        ui.horizontal(|ui| {
            ui.label(i18n::tr("負荷"));
            let mut load = self.settle.load.clone();
            egui::ComboBox::from_id_salt("settle_load")
                .width(70.0)
                .selected_text(if load.is_empty() { i18n::tr("自動") } else { load.as_str() })
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut load, String::new(), i18n::tr("自動"));
                    // (the circuit is built only while the list is open)
                    for r in self.sim_circuit().map(|c| load_candidates(&c)).unwrap_or_default() {
                        ui.selectable_value(&mut load, r.clone(), r);
                    }
                })
                .response
                .on_hover_text(i18n::tr("電力を受け取る部品 (出力と GND の間の抵抗か電流源)。「自動」は、いちばん電力を使っているものです"));
            self.settle.load = load;
            ui.label(i18n::tr("刻み"));
            ui.add(egui::TextEdit::singleline(&mut self.settle.tstep).desired_width(36.0)).on_hover_text(i18n::tr("計算の刻みの最大 (秒)。スイッチングの 1 周期の 1/40 くらい。500 kHz なら 50n"));
            ui.label(i18n::tr("最長"));
            ui.add(egui::TextEdit::singleline(&mut self.settle.limit).desired_width(36.0)).on_hover_text(i18n::tr("回路の中の時間 (秒) で、ここまで解いても落ち着かなければ止めます。ふつうは、これよりずっと早く止まります"));
        });
        ui.horizontal(|ui| {
            one = crate::widgets::primary_button(ui, None, "落ち着くまで解いて測る").on_hover_text(i18n::tr("電源を入れたところから解き、出力の電圧と入力の電流の平均が動かなくなったら止めて、最後の周期で測ります。終了時間を決める必要はありません")).clicked();
            crate::icons::help(ui, "DC-DC コンバーターの電圧は、いつも細かく揺れています。そこで 1 周期ごとの平均を見て、動かなくなったら「落ち着いた」とします。損失は、部品に入った電力から出た電力を引いた、熱になる分です。IC の損失は、モデルに入っている分 (スイッチの抵抗・切り替わり・自分で使う電流) だけです。コイルの鉄損は入っていません。コイルの抵抗は、値に DCR=0.05 のように書くか、型番の部品を使うと入ります");
        });
        ui.horizontal(|ui| {
            ui.label(i18n::tr("負荷の電流"));
            ui.add(egui::TextEdit::singleline(&mut self.settle.amps).desired_width(110.0).hint_text(i18n::tr("自動"))).on_hover_text(i18n::tr("曲線の点にする電流 (A)。例: 0.1, 0.5, 1, 2。空なら、回路図の負荷の 1/10 から 1 倍までの 6 点です"));
            ui.label("A");
        });
        let sources = self.settle_sources();
        ui.horizontal(|ui| {
            ui.label(i18n::tr("入力"));
            let mut s = self.settle_source().unwrap_or_default();
            egui::ComboBox::from_id_salt("settle_source")
                .width(48.0)
                .selected_text(s.as_str())
                .show_ui(ui, |ui| {
                    for r in &sources {
                        ui.selectable_value(&mut s, r.clone(), r);
                    }
                })
                .response
                .on_hover_text(i18n::tr("電圧を変える電源"));
            self.settle.source = s;
            ui.add(egui::TextEdit::singleline(&mut self.settle.volts).desired_width(80.0).hint_text(i18n::tr("そのまま"))).on_hover_text(i18n::tr("入力の電圧 (V)。例: 9, 12, 24。電圧ごとに 1 本の曲線になります。空なら回路図の値のままです"));
            ui.label("V");
            sweep = ui.button(i18n::tr("効率の曲線")).on_hover_text(i18n::tr("負荷の電流を変えながら効率を測り、グラフにします。重いほうから軽いほうへ、前の点の落ち着いた状態から続けて解くので、点ごとに電源を入れ直すより速く済みます")).clicked();
        });
        if one {
            self.run_settle(true);
        }
        if sweep {
            self.run_efficiency(true);
        }
        self.settle_result(ui);
    }

    fn settle_result(&mut self, ui: &mut egui::Ui) {
        let now = self.signature();
        let stale = |ui: &mut egui::Ui, sig: &str| {
            if sig != now {
                ui.label(egui::RichText::new(i18n::tr("測ったあとで回路が変わりました")).small().color(crate::theme::warn()));
            }
        };
        match &self.settle.one {
            Some((sig, Ok(r))) => {
                ui.separator();
                stale(ui, sig);
                reading_ui(ui, r);
            }
            Some((_, Err(e))) => {
                ui.colored_label(crate::theme::error(), i18n::tr_dyn(e));
            }
            None => {}
        }
        let mut pick = None;
        match &self.settle.sweep {
            Some((sig, Ok(r))) => {
                ui.separator();
                ui.label(egui::RichText::new(i18n::trf!("効率の曲線 (負荷 {})", r.load)).strong());
                stale(ui, sig);
                egui::Grid::new("settle_sweep").num_columns(5).striped(true).spacing([10.0, 3.0]).show(ui, |ui| {
                    for (h, tip) in [("入力", ""), ("負荷", "負荷の電流。押すと、その点の損失の内訳を下に出します"), ("効率", ""), ("出力", "出力の電圧の平均"), ("損失", "熱になる電力の合計")] {
                        ui.label(egui::RichText::new(i18n::tr_dyn(h)).strong()).on_hover_text(i18n::tr_dyn(tip));
                    }
                    ui.end_row();
                    for (k, c) in r.curves.iter().enumerate() {
                        for (i, (a, p)) in c.points.iter().enumerate() {
                            ui.label(if i == 0 { c.vin.map_or("—".into(), |v| eng(v, "V")) } else { String::new() });
                            if ui.selectable_label(self.settle.sel == (k, i), eng(*a, "A")).clicked() {
                                pick = Some((k, i));
                            }
                            match p {
                                Ok(p) => {
                                    let e = p.efficiency.map_or("—".into(), |e| format!("{:.1} %", 100.0 * e));
                                    if p.settled {
                                        ui.label(e);
                                    } else {
                                        ui.label(egui::RichText::new(format!("⚠ {e}")).color(crate::theme::warn())).on_hover_text(i18n::tr("時間内に落ち着きませんでした。「最長」を延ばすか、この電流を出せる電源かを確かめてください"));
                                    }
                                    ui.label(p.loads.first().map_or("—".into(), |l| eng(l.volts, "V")));
                                    ui.label(eng(p.p_in - p.p_out, "W"));
                                }
                                Err(e) => {
                                    ui.colored_label(crate::theme::error(), "×").on_hover_text(i18n::tr_dyn(e));
                                }
                            }
                            ui.end_row();
                        }
                    }
                });
                if let Some((a, Ok(p))) = r.curves.get(self.settle.sel.0).and_then(|c| c.points.get(self.settle.sel.1)) {
                    ui.label(egui::RichText::new(i18n::trf!("{} のときの損失", eng(*a, "A"))).small());
                    losses_ui(ui, p, "settle_point");
                }
            }
            Some((_, Err(e))) => {
                ui.colored_label(crate::theme::error(), i18n::tr_dyn(e));
            }
            None => {}
        }
        if let Some(s) = pick {
            self.settle.sel = s;
            self.settle.open = true;
            self.wave_mode = WaveMode::Settle;
        }
    }

    pub(super) fn settle_wave_panel(&mut self, ui: &mut egui::Ui) {
        let Some((_, Ok(r))) = &self.settle.sweep else { return };
        let mut close = false;
        ui.horizontal(|ui| {
            crate::widgets::heading_inline(ui, i18n::tr("負荷の電流と効率")).on_hover_text(i18n::tr("軽い負荷では、IC が自分で使う電力の割合が増えて効率が下がります。重い負荷では、電流の 2 乗で増える抵抗の損失が効いてきます"));
            if crate::widgets::close_x(ui, "効率の曲線") {
                close = true;
            }
            plot::help_button(ui);
            for (k, c) in r.curves.iter().enumerate() {
                if let Some(v) = c.vin {
                    ui.label(egui::RichText::new(format!("■ {}", eng(v, "V"))).color(plot::series(k))).on_hover_text(i18n::tr("この色が、この入力の電圧の曲線です"));
                }
            }
            ui.small(i18n::tr("横 = 負荷の電流 / 縦 = 効率 (%)"));
        });
        let owned: Vec<(String, Vec<f64>, Vec<f64>)> = r
            .curves
            .iter()
            .map(|c| {
                let (t, v) = c.points.iter().filter_map(|(a, p)| p.as_ref().ok()?.efficiency.map(|e| (*a, 100.0 * e))).unzip();
                (c.vin.map_or(i18n::tr("効率").to_string(), |v| i18n::trf!("入力 {}", eng(v, "V"))), t, v)
            })
            .collect();
        let traces: Vec<Trace> = owned.iter().enumerate().map(|(k, (n, t, v))| Trace { name: n, color: plot::series(k), t, v, dots: true }).collect();
        let style = Style { unit: " %", x_unit: "A", x_name: "I", plain_y: true, db_ref: None };
        let (rect, _) = ui.allocate_exact_size(ui.available_size(), Sense::hover());
        plot::draw_group(ui, rect, egui::Id::new("settle_plot"), &traces, &mut self.settle.plot, 0, &style, true);
        if close {
            self.settle.open = false;
        }
    }
}

/// The best point of a sweep: (curve, amps, efficiency).
fn best(r: &EfficiencySweep) -> Option<(usize, f64, f64)> {
    r.curves.iter().enumerate().flat_map(|(k, c)| c.points.iter().filter_map(move |(a, p)| Some((k, *a, p.as_ref().ok()?.efficiency?)))).max_by(|a, b| a.2.total_cmp(&b.2))
}

fn reading_ui(ui: &mut egui::Ui, r: &SettleReading) {
    if r.settled {
        ui.label(egui::RichText::new(i18n::trf!("✓ 電源を入れて {} で落ち着きました", sim_core::format_time(r.settled_at))).color(crate::theme::ok()));
    } else {
        ui.label(egui::RichText::new(i18n::trf!("⚠ {} まで解いても、{} がまだ動いています ({:.1} %)", sim_core::format_time(r.solved), r.drift_of, 100.0 * r.drift)).color(crate::theme::warn()))
            .on_hover_text(i18n::tr("「最長」を延ばしてください。延ばしても止まらないときは、発振・過電流の保護のくり返し (ヒカップ) を疑い、「過渡解析」の波形で出力を見てください"));
    }
    egui::Grid::new("settle_reading").num_columns(2).spacing([10.0, 3.0]).show(ui, |ui| {
        for l in &r.loads {
            ui.label(i18n::trf!("出力 {} ({})", l.net, l.part));
            ui.label(format!("{} × {} = {}", eng(l.volts, "V"), eng(l.amps.abs(), "A"), eng(l.watts, "W")));
            ui.end_row();
            ui.label(i18n::tr("リップル")).on_hover_text(i18n::tr("出力の揺れの、いちばん高い所といちばん低い所の差"));
            ui.label(eng(l.ripple, "Vpp"));
            ui.end_row();
        }
        for (p, w) in &r.inputs {
            ui.label(i18n::trf!("入力 {p}"));
            ui.label(eng(*w, "W"));
            ui.end_row();
        }
        if r.freq > 0.0 || !r.regular {
            ui.label(i18n::tr("スイッチング"));
            if r.regular {
                ui.label(eng(r.freq, "Hz"));
            } else {
                ui.label(i18n::tr("周期が一定でない")).on_hover_text(i18n::tr("軽い負荷でパルスを間引いているか、比較器でオン・オフする方式です。たくさんのパルスの平均で測っています"));
            }
            ui.end_row();
        }
        if let Some(e) = r.efficiency {
            ui.label(egui::RichText::new(i18n::tr("効率")).strong());
            ui.label(egui::RichText::new(format!("{:.1} %", 100.0 * e)).strong()).on_hover_text(i18n::tr("出力の電力 ÷ 入力の電力。残りは熱になります"));
            ui.end_row();
        }
    });
    losses_ui(ui, r, "settle_losses");
}

/// The parts' losses, largest first, with a bar each: those that matter (over 1 % of the sum).
fn losses_ui(ui: &mut egui::Ui, r: &SettleReading, id: &str) {
    let sum: f64 = r.losses.iter().map(|x| x.1.max(0.0)).sum();
    if sum <= 0.0 {
        return;
    }
    egui::Grid::new(id).num_columns(3).spacing([8.0, 2.0]).show(ui, |ui| {
        for (p, w) in r.losses.iter().filter(|x| x.1 > 0.01 * sum) {
            ui.label(p);
            let (rect, _) = ui.allocate_exact_size(Vec2::new(110.0, 10.0), Sense::hover());
            ui.painter().rect_filled(rect, 2.0, ui.visuals().faint_bg_color);
            let share = (w / sum) as f32;
            ui.painter().rect_filled(egui::Rect::from_min_size(rect.min, Vec2::new(rect.width() * share, rect.height())), 2.0, crate::theme::warn());
            ui.label(format!("{} ({:.0} %)", eng(*w, "W"), 100.0 * share));
            ui.end_row();
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_buck_sample_is_measured_and_its_curve_is_drawn() {
        let mut e = SchEditor::default();
        e.load_path(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples/buck_losses.schjson"));
        e.run_settle(false);
        let r = e.settle.one.as_ref().unwrap().1.as_ref().unwrap();
        // all that is lost is the coil's half ohm (and a little in the capacitor)
        let i = r.loads[0].amps;
        assert!(r.settled && r.loads[0].part == "R1" && (r.efficiency.unwrap() - 1.0 / (1.0 + 0.5 * i / r.loads[0].volts)).abs() < 2e-3, "{r:?}");
        // the settled periods are in the waveform viewer
        assert!(e.has_wave() && e.tran_signal_max("V(OUT)").is_some());
        e.set_efficiency("0.5,1", None);
        e.run_efficiency(false);
        assert_eq!(e.settle.sweep.as_ref().unwrap().1.as_ref().unwrap().curves[0].points.len(), 2, "{}", e.status);
        assert!(e.has_wave());
        let ctx = egui::Context::default();
        let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 900.0))), ..Default::default() };
        let mut out = ctx.run_ui(input, |ui| {
            e.panel_settle(ui);
            e.settle_wave_panel(ui);
        });
        out.textures_delta.clear();
        e.settle.amps = "x".into();
        e.run_efficiency(false);
        assert!(!e.has_wave() && e.status.contains("負荷の電流"), "{}", e.status);
    }
}
