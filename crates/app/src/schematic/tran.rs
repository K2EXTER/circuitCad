//! Transient analysis and the oscilloscope-style viewer.

use super::*;

/// The bands (a fraction of the step) of the settling-time rows under "ステップ応答の指標".
const SETTLE_BANDS: [f64; 4] = [1e-2, 1e-3, 1e-4, 3e-5];

/// Signals the viewer lists: the nets and currents, and the pins' wire nodes `V(REF.PIN.wire)` of a post-layout run (the copper's
/// inductance and capacitance act between the net and that node). Other names with a dot are the insides of parts.
fn shown_signal(name: &str) -> bool {
    !name.contains('.') || name.ends_with(".wire)")
}

impl SchEditor {
    /// Switch the waveform viewer to the amplitude spectrum (command line `--spectrum`).
    pub fn show_spectrum(&mut self) {
        if let Some(v) = self.tran.as_mut() {
            v.spectrum = true;
        }
    }

    pub fn analyze_tran(&mut self) {
        self.last_run = LastRun::Tran;
        self.run_tran();
    }

    /// The transient analysis from the screen (its button, F5, "10 倍の長さで"): solved on another thread, so the window keeps
    /// drawing; the status line shows the time, how far it is and "止める (Esc)" (`running`). In the tests it is solved at once.
    pub(super) fn start_tran(&mut self) {
        self.start_tran_as(tran_estimate::TranStart::Ask);
    }

    /// `start_tran`, asking first when the run looks long (`TranStart::Ask`, `tran_estimate`) or keeping only the watched signals.
    pub(super) fn start_tran_as(&mut self, how: tran_estimate::TranStart) {
        use tran_estimate::TranStart;
        self.last_run = LastRun::Tran;
        if cfg!(test) {
            self.run_tran();
            return;
        }
        let Some((tstop, tstep)) = self.tran_times() else {
            self.run_tran();
            return;
        };
        let circuit = match self.sim_circuit() {
            Ok(c) => c,
            Err(errs) => {
                self.finish_tran(tstop, Err(errs));
                return;
            }
        };
        let nodes = circuit.names.len();
        if how == TranStart::Ask {
            let e = tran_estimate::estimate(self.tran_speed.as_ref(), tstop, tstep, Some(nodes), nodes + circuit.elements.len());
            if e.is_long() {
                self.tran_ask = Some(e);
                return;
            }
        }
        // "見ている信号だけ": those picked in the viewer, or the nets' voltages when none is
        let watched = self.watched_signals();
        let reduced = how == TranStart::Watched;
        // a run already going is stopped: the new one is for the circuit as it is now
        self.stop_tran_job();
        let watch = std::sync::Arc::new(sim_core::TranWatch::default());
        let (tx, rx) = std::sync::mpsc::channel();
        let (w, settings, options) = (watch.clone(), TranSettings { tstop, tstep, uic: self.tran_uic }, sim_core::options());
        // "発熱を入れる": the transistors warm themselves as the run goes (`tran_thermal`; it cannot be stopped half way)
        let heat = self.tran_heat.then(|| self.with_library_ratings());
        std::thread::spawn(move || {
            sim_core::set_options(options);
            if let Some(sch) = heat {
                let out = sim_core::tran_thermal::transient_thermal(&sch, &circuit, &settings, T_NOM_C);
                let _ = tx.send(out.map_err(|e| vec![e.to_string()]));
                return;
            }
            let keep = |n: &str| if watched.is_empty() { n.starts_with("V(") && !n.contains('.') } else { watched.iter().any(|w| w == n) };
            let keep: Option<&dyn Fn(&str) -> bool> = if reduced { Some(&keep) } else { None };
            let out = sim_core::TranRun::start(&circuit, &settings, keep).and_then(|mut run| {
                run.watch(w);
                run.advance_to(settings.tstop)?;
                Ok(run.finish())
            });
            let _ = tx.send(out.map_err(|e| vec![e.to_string()]));
        });
        let nominal = (tstop / tstep).max(1.0) + 1.0;
        self.tran_job = Some(TranJob { watch, rx, started: std::time::Instant::now(), tstop, nominal, nodes, reduced, made: self.made_now() });
        // the status line's left shows the run itself ("〈what〉を計算中…", `running`)
        self.status.clear();
    }

    /// Takes the result of the transient run on another thread when it has come (every frame, `poll_jobs`).
    pub(super) fn poll_tran_job(&mut self, ctx: &egui::Context) {
        let Some(job) = &self.tran_job else { return };
        match job.rx.try_recv() {
            Ok(outcome) => {
                let tstop = job.tstop;
                let (nodes, nominal, secs, reduced) = (job.nodes, job.nominal, job.started.elapsed().as_secs_f64(), job.reduced);
                let made = job.made.clone();
                self.tran_job = None;
                if let Ok(r) = &outcome {
                    self.note_tran_speed(r, nodes, nominal, secs, reduced);
                }
                self.job_made = Some(made);
                self.finish_tran(tstop, outcome);
                self.job_made = None;
                if reduced && self.tran.as_ref().is_some_and(|v| v.outcome.is_ok()) {
                    self.status = i18n::trf!("{}。見ている信号だけを残しました", self.status);
                }
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => ctx.request_repaint_after(std::time::Duration::from_millis(100)),
            Err(std::sync::mpsc::TryRecvError::Disconnected) => self.tran_job = None,
        }
    }

    /// Stops the transient run on another thread (it ends at its next step; what it sends then is not waited for). The result
    /// shown before stays.
    pub(super) fn stop_tran_job(&mut self) {
        if let Some(job) = self.tran_job.take() {
            job.watch.stop.store(true, std::sync::atomic::Ordering::Relaxed);
            self.status = i18n::tr("過渡解析を途中で止めました。前の結果はそのままです").to_string();
        }
    }

    /// Picks the signals of the power box (command line `--power <in V> <in I> <out V> <out I>`).
    pub fn set_power_signals(&mut self, names: [String; 4]) {
        if let Some(v) = self.tran.as_mut() {
            v.power = names;
        }
    }

    /// Shows the transient result as logic lanes and buses (command line `--digital`).
    pub fn show_digital(&mut self) {
        if let Some(v) = self.tran.as_mut() {
            v.logic = true;
        }
    }

    /// Picks the nets whose waveforms are drawn (command line `--signals CLK,Q1,Q2`).
    pub fn set_tran_signals(&mut self, nets: &str) {
        if let Some(v) = self.tran.as_mut() {
            // a net is its voltage; a signal written whole (`P(Q1)`, `I(R1)`) is itself
            v.selected = split_signals(nets).into_iter().map(|n| if n.contains('(') { n.to_string() } else { format!("V({n})") }).collect();
        }
    }

    /// Puts the waveform viewer's measurement cursors A and B (s): command line `--cursors A,B`.
    pub fn set_tran_cursors(&mut self, a: f64, b: f64) {
        if let Some(v) = self.tran.as_mut() {
            v.plot.cursors = [Some(a), Some(b)];
        }
    }

    #[cfg(test)]
    /// Largest value of a signal (`V(R2.1.wire)`) in the last transient run.
    pub fn tran_signal_max(&self, name: &str) -> Option<f64> {
        let r = self.tran.as_ref()?.outcome.as_ref().ok()?;
        r.signal(name).map(|s| s.values.iter().copied().fold(f64::NEG_INFINITY, f64::max))
    }

    pub fn set_tran_settings(&mut self, tstop: &str, tstep: &str) {
        self.tran_tstop = tstop.into();
        self.tran_tstep = tstep.into();
    }

    /// (end time, largest step) from the two fields; a blank step is chosen from the end time (`sim_core::auto_tstep`).
    pub(super) fn tran_times(&self) -> Option<(f64, f64)> {
        let tstop = parse_value(&self.tran_tstop)?;
        let tstep = if self.tran_tstep.trim().is_empty() { sim_core::auto_tstep(tstop) } else { parse_value(&self.tran_tstep)? };
        Some((tstop, tstep))
    }

    /// The currents and voltages of the last transient run for the board's noise maps: what each part puts into each net, and each
    /// net's voltage, over the second half of the run (past the start-up); runs it first when there is none or the schematic changed.
    pub(crate) fn noise_inputs(&mut self) -> Result<(pcb_core::noisemap::NoiseInput, pcb_core::efield::EInput), String> {
        if self.tran.as_ref().is_none_or(|t| t.signature != self.signature()) {
            self.run_tran();
        }
        let Some(t) = &self.tran else { return Err("過渡解析を実行できませんでした".into()) };
        let tr = match &t.outcome {
            Ok(tr) => tr,
            Err(e) => return Err(format!("過渡解析が失敗しました: {} (回路図の「過渡解析」で原因を確かめてください)", e.first().cloned().unwrap_or_default())),
        };
        let c = self.sim_circuit().map_err(|e| e.first().cloned().unwrap_or_default())?;
        let (dt, parts) = sim_core::part_net_currents_tran(&c, tr, 0.5, 0);
        if parts.is_empty() {
            return Err("過渡解析に電流の流れる部品がありません".into());
        }
        let (dv, nets) = sim_core::net_voltages_tran(&c, tr, 0.5, 0);
        Ok((
            pcb_core::noisemap::NoiseInput { dt, parts: parts.into_iter().map(|(refdes, net, i)| pcb_core::noisemap::PartCurrent { refdes, net, i }).collect() },
            pcb_core::efield::EInput { dt: dv, nets: nets.into_iter().map(|(net, v)| pcb_core::efield::NetVoltage { net, v }).collect() },
        ))
    }

    /// Each net's voltage over the transient run (run now if it is missing or stale), for the board's creepage check.
    pub(crate) fn creep_input(&mut self) -> Result<pcb_core::creepage::CreepInput, String> {
        if self.tran.as_ref().is_none_or(|t| t.signature != self.signature()) {
            self.run_tran();
        }
        let Some(t) = &self.tran else { return Err("過渡解析を実行できませんでした".into()) };
        match &t.outcome {
            Ok(tr) => Ok(pcb_core::creepage::CreepInput::from_signals(tr.signals.iter().map(|s| (s.name.as_str(), s.values.as_slice())))),
            Err(e) => Err(format!("過渡解析が失敗しました: {} (回路図の「過渡解析」で原因を確かめてください)", e.first().cloned().unwrap_or_default())),
        }
    }

    pub(super) fn run_tran(&mut self) {
        let Some((tstop, tstep)) = self.tran_times() else {
            self.status = "終了時間を数値で入力してください (例: 10m)。刻みは空欄なら自動で、入れるなら数値で (例: 10u)".into();
            return;
        };
        let started = std::time::Instant::now();
        let outcome = match self.sim_circuit() {
            Err(errs) => Err(errs),
            Ok(c) => {
                let settings = TranSettings { tstop, tstep, uic: self.tran_uic };
                let out = if self.tran_heat {
                    sim_core::tran_thermal::transient_thermal(&self.with_library_ratings(), &c, &settings, T_NOM_C)
                } else {
                    transient(&c, &settings)
                }
                .map_err(|e| vec![e.to_string()]);
                if let Ok(r) = &out {
                    self.note_tran_speed(r, c.names.len(), (tstop / tstep).max(1.0) + 1.0, started.elapsed().as_secs_f64(), false);
                }
                out
            }
        };
        self.finish_tran(tstop, outcome);
    }

    /// Keeps how fast a finished run was, for the next estimate (`tran_estimate`). A run keeping fewer signals keeps the count of
    /// the last full one.
    fn note_tran_speed(&mut self, r: &sim_core::TranResult, nodes: usize, nominal: f64, secs: f64, reduced: bool) {
        if r.time.len() < 2 {
            return;
        }
        let points = r.time.len() as f64;
        let signals = match (&self.tran_speed, reduced) {
            (Some(sp), true) => sp.signals,
            _ => r.signals.len(),
        };
        self.tran_speed = Some(tran_estimate::TranSpeed { nodes, ratio: points / nominal, secs_per_point: secs / points, signals });
    }

    /// Fills the transient boxes and starts the run as the button does, asking first when it looks long (command line
    /// `--tran-ask stop step`).
    pub fn start_tran_asking(&mut self, tstop: &str, tstep: &str) {
        self.set_tran_settings(tstop, tstep);
        self.start_tran();
    }

    /// Shows a transient result: the traces picked, the status, the capacitors' ripple, the viewer.
    pub(super) fn finish_tran(&mut self, tstop: f64, outcome: Result<sim_core::TranResult, Vec<String>>) {
        let mut selected = BTreeSet::new();
        if let Ok(r) = &outcome {
            for sg in r.signals.iter().filter(|s| s.unit == "V" && !s.name.contains('.')).take(4) {
                selected.insert(sg.name.clone());
            }
        }
        self.apply_lesson_traces("tran", &mut selected, |n| outcome.as_ref().is_ok_and(|r| r.signal(n).is_some()));
        self.status = match &outcome {
            Ok(r) => format!("過渡解析: 完了 ({} 点, 再試行 {} 回)", r.time.len(), r.retries),
            Err(e) => format!("過渡解析に失敗: {}", e.first().cloned().unwrap_or_default()),
        };
        // the capacitors' ripple current and life, from the second half of the run
        let ambient = self.temp_c.trim().parse::<f64>().ok().filter(|v| *v > -273.0 && *v < 1000.0).unwrap_or(T_NOM_C);
        let parts = outcome.as_ref().map(|r| sim_core::ripple_reports(&self.with_library_ratings(), r, ambient)).unwrap_or_default();
        // the moments a part goes past its rating (the circuit again, for which nodes each part's pins are on)
        let mut outcome = outcome;
        let peaks = match (&mut outcome, self.sim_circuit()) {
            (Ok(r), Ok(c)) => {
                let sch = self.with_library_ratings();
                let found = sim_core::tran_ratings::check_peaks(&sch, &c, r);
                // each transistor's power, to show beside the voltages and currents (`P(Q1)`)
                let powers = sim_core::tran_power::transistor_power_signals(&sch, &c, r);
                r.signals.extend(powers);
                found
            }
            _ => vec![],
        };
        let ghost = self.tran.as_ref().and_then(|v| v.ghost.clone());
        let power = self.tran.as_ref().map(|v| v.power.clone()).unwrap_or_default();
        // the digital view stays as it was (or opens by itself for a circuit with logic parts)
        let (logic, logic_vcc, logic_radix) = match self.tran.as_ref() {
            Some(v) => (v.logic, v.logic_vcc.clone(), v.logic_radix),
            None => (false, String::new(), Default::default()),
        };
        self.tran = Some(TranView {
            ghost,
            power,
            parts,
            peaks,
            outcome,
            selected,
            plot: PlotState::new(tstop),
            spectrum: false,
            spec_t0: sim_core::format_value(tstop * 0.1),
            spec_t1: sim_core::format_value(tstop),
            spec_plot: None,
            spec_cache: None,
            thd_f0: String::new(),
            signature: self.signature(),
            logic,
            logic_vcc,
            logic_radix,
        });
        self.mark_made("tran");
        self.wave_mode = WaveMode::Tran;
    }

    /// Transient waveforms.
    pub(super) fn tran_wave_panel(&mut self, ui: &mut egui::Ui) {
        let Some(view) = self.tran.as_mut() else { return };
        let (bench, bench_ui) = (&mut self.bench.tran, &mut self.bench_ui);
        let tab_request = &mut self.tran_tab_request;
        let mut close = false;
        let mut start_probe = false;
        let probing = self.noise_pick && self.pick_probe;
        let mut longer = false;
        let TranView { outcome, selected, plot: st, spectrum, spec_t0, spec_t1, spec_plot, spec_cache, thd_f0, ghost, power, parts, peaks, logic, logic_vcc, logic_radix, .. } = view;
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new(i18n::tr("過渡解析の波形")).strong().color(crate::theme::info()));
            if crate::widgets::close_x(ui, "波形") {
                close = true;
            }
            if ui.checkbox(spectrum, i18n::tr("スペクトル表示")).on_hover_text(i18n::tr("波形を周波数ごとの成分 (スペクトル) に分けて表示します。ノイズやリップルの周波数、ひずみを調べるときに使います")).changed() && *spectrum {
                *logic = false;
            }
            if ui.checkbox(logic, i18n::tr("デジタル表示")).on_hover_text(i18n::tr("選んだ電圧を、ロジックアナライザのように High / Low の帯で表示します。D0・D1 のように番号だけが違うネットは 1 本のバスにまとめて、値を数字で出します。しきい値は 74HC と同じ、電源の 30 % と 70 % (その間は不定 X で赤)")).changed() && *logic {
                *spectrum = false;
            }
            if *logic {
                ui.label(i18n::tr("電源"));
                ui.add(egui::TextEdit::singleline(logic_vcc).desired_width(44.0).hint_text(i18n::tr("自動")))
                    .on_hover_text(i18n::tr("しきい値を決める電源電圧 (V)。空欄なら、選んだ信号のいちばん高い電圧を電源とみなします。3.3V の回路なら 3.3 と入れてください"));
                ui.label("V");
                use crate::logic_plot::Radix;
                let group_id = egui::Id::new("logic_group_buses");
                let mut group: bool = ui.data_mut(|d| *d.get_persisted_mut_or_insert_with(group_id, || true));
                if ui.checkbox(&mut group, i18n::tr("バスにまとめる")).on_hover_text(i18n::tr("D0・D1 … のように番号だけが違うネットを 1 本のバスにまとめます。インバータの列 (N1・N2 …) のように、バスではないものまでまとまるときは外してください")).changed() {
                    ui.data_mut(|d| d.insert_persisted(group_id, group));
                }
                for (r, name) in [(Radix::Dec, "10進"), (Radix::Hex, "16進"), (Radix::Bin, "2進")] {
                    ui.selectable_value(logic_radix, r, i18n::tr(name))
                        .on_hover_text(i18n::tr("バスの値の書き方: 10 進数・16 進数 (末尾に h)・2 進数。不定のビットがあるときは X"));
                }
            }
            if *spectrum {
                ui.label(i18n::tr("解析範囲"));
                let tip = "スペクトルを計算する時間の範囲 (秒)。立ち上がり直後を除いた範囲を指定してください。縦軸は各周波数の成分の振幅 (ピーク値の V。目盛りは対数)";
                ui.add(egui::TextEdit::singleline(spec_t0).desired_width(70.0)).on_hover_text(tip);
                ui.label("〜");
                ui.add(egui::TextEdit::singleline(spec_t1).desired_width(70.0)).on_hover_text(tip);
                ui.label(i18n::tr("秒"));
            } else {
                plot::help_button(ui);
                // the range of the groups that are on screen (voltage, current), as one small button
                if let Ok(res) = &*outcome {
                    let units: Vec<&str> = res.signals.iter().filter(|s| shown_signal(&s.name) && selected.contains(&s.name)).map(|s| s.unit).collect();
                    let mut groups: Vec<(usize, &str)> = vec![];
                    if units.contains(&"V") {
                        groups.push((0, "V"));
                    }
                    if units.iter().any(|u| unit_group(u) == 1) {
                        groups.push((1, "A"));
                    }
                    if units.contains(&"W") {
                        groups.push((2, "W"));
                    }
                    if units.contains(&"°C") {
                        groups.push((3, "°C"));
                    }
                    plot::range_button(ui, st, "s", &groups);
                }
            }
        });
        match outcome {
            Err(msgs) => {
                for m in msgs {
                    ui.colored_label(crate::theme::error(), i18n::tr_dyn(m));
                }
            }
            Ok(res) => {
                ui.horizontal_top(|ui| {
                    let order: Vec<&str> = res.signals.iter().filter(|s| shown_signal(&s.name)).map(|s| s.name.as_str()).collect();
                    ui.vertical(|ui| {
                        // wide enough for a column per signal (the table scrolled sideways and hid the last one) and for the
                        // four figure tabs on one line
                        let columns = order.iter().filter(|n| selected.contains(**n)).take(6).count();
                        ui.set_width((100.0 + 80.0 * columns as f32).clamp(440.0, 580.0));
                        // the column scrolls as one, so the signal list is never cut off below the panel
                        egui::ScrollArea::vertical().id_salt("tran_left").auto_shrink([false, false]).show(ui, |ui| {
                        let bar = crate::widgets::segment_row_icons(
                            ui,
                            &[
                                (Some(crate::icons::Icon::Pick), if probing { "選択中… (Esc)" } else { "回路図で選ぶ" }, None),
                                (None, "選択をクリア", selected.is_empty().then_some("選んだ点がありません")),
                                (None, if ghost.is_some() { "前の波形を消す" } else { "いまの波形を残す" }, None),
                            ],
                            probing.then_some(0),
                        );
                        if bar[0].clicked() {
                            start_probe = true;
                        }
                        bar[0].clone().on_hover_text(i18n::tr("押してから回路図をクリックします。ピンや配線 = その点の電圧、部品の本体 (Shift+ピンでも可) = その部品の電流の波形が追加されます。何か所でも続けて選べます (Esc か右クリックで終了)"));
                        if bar[1].clicked() {
                            selected.clear();
                        }
                        bar[1].clone().on_hover_text(i18n::tr("選んだ信号を、すべて外します"));
                        if bar[2].clicked() {
                            if ghost.is_some() {
                                *ghost = None;
                            } else {
                                let sigs = order
                                    .iter()
                                    .filter(|n| selected.contains(**n))
                                    .filter_map(|n| res.signal(n))
                                    .map(|sg| GhostSig { base: sg.name.clone(), name: format!("{} (前)", sg.name), group: unit_group(sg.unit), v: sg.values.clone() })
                                    .collect();
                                *ghost = Some(Ghost { x: res.time.clone(), sigs });
                            }
                        }
                        bar[2].clone().on_hover_text(i18n::tr("選んでいる波形のコピーを、うすい色で残します。部品の値を変えて計算し直すと、変える前 (うすい線) と後 (こい線) を重ねて比べられます。残した後は、もう一度押すと消えます"));
                        // the signals to show, side by side so a short list takes a line or two (it used to sit at the bottom and
                        // was cut off by the panel's edge)
                        wave::signal_list(ui, "tran", &order, selected);
                        // (under the list, so that the list stays at its place whatever there is to say)
                        // the notices sit in this column, not over the graph: a few of them took half its height
                        // "starting from all zero" is the normal way into an oscillator: a calm note, not a warning
                        crate::widgets::warning_lines(ui, "tran_warn", &res.warnings, |w| w.contains("普通のことです"));
                        // a picture that does not move in its second half: the end time may be too short for what the circuit does (a blinker
                        // with a period of a second, seen for 20 ms, is a flat line)
                        let half = res.time.last().copied().unwrap_or(0.0) * 0.5;
                        let seen: Vec<_> = res.signals.iter().filter(|s| s.unit == "V" && shown_signal(&s.name) && selected.contains(&s.name)).collect();
                        // flat = in the second half no signal moves by more than 2% of the largest voltage on the picture
                        let scale = seen.iter().flat_map(|sg| sg.values.iter()).fold(0.0f64, |m, v| m.max(v.abs()));
                        let flat = !seen.is_empty()
                            && seen.iter().all(|sg| {
                                let tail: Vec<f64> = res.time.iter().zip(&sg.values).filter(|(t, _)| **t >= half).map(|(_, v)| *v).collect();
                                let (lo, hi) = tail.iter().fold((f64::MAX, f64::MIN), |(lo, hi), v| (lo.min(*v), hi.max(*v)));
                                !tail.is_empty() && hi - lo < 0.02 * scale + 1e-3
                            });
                        if flat {
                            // one short line; the reasoning sits behind the (?)
                            ui.horizontal_wrapped(|ui| {
                                ui.colored_label(crate::theme::warn(), i18n::tr("▲ 後半ほとんど動いていません"));
                                crate::icons::help(ui, "回路が落ち着いたのかもしれませんが、点滅や充放電が見たいときは、終了時間が短すぎる (動きが始まる前に終わっている) ことがあります。");
                                if ui.button(i18n::tr("終了時間を10倍にして計算し直す")).on_hover_text(i18n::tr("終了時間の欄を10倍にして、もう一度過渡解析を実行します")).clicked() {
                                    longer = true;
                                }
                            });
                        }
                        if !peaks.is_empty() {
                            peak_lines(ui, peaks, st, selected);
                        }
                        if !parts.is_empty() {
                            // open at first only when a part is past or near its rating: all-green lines are not worth the plot's height
                            egui::CollapsingHeader::new(i18n::tr("部品の定格 (リップル電流・寿命)")).default_open(parts.iter().any(|r| r.level.is_some())).show(ui, |ui| {
                                for r in parts.iter() {
                                    let color = match r.level {
                                        Some(sim_core::RatingLevel::Over) => crate::theme::error(),
                                        Some(sim_core::RatingLevel::Caution) => crate::theme::warn(),
                                        None => crate::theme::ok(),
                                    };
                                    ui.colored_label(color, i18n::tr_dyn(&r.message()));
                                    if !r.hint().is_empty() {
                                        ui.small(i18n::tr_dyn(&r.hint()));
                                    }
                                    if let Some(t) = r.life_text() {
                                        ui.label(t);
                                    }
                                }
                                crate::icons::help_small(ui, "リップル電流と寿命の見積もり", "リップル電流は、計算の後半の波形の交流分の実効値です。寿命は「温度が 10℃ 下がると 2 倍」の目安で、データシートの条件 (定格電圧・定格リップル電流) での値から見積もります。実際の寿命は、使い方で大きく変わります。定格電流のあるコイル (パワーインダクタ) は、計算の後半の電流の実効値を定格電流 (発熱で決まる) と、電流の最大を飽和電流 (インダクタンスが下がり始める) と比べます");
                            });
                        }
                        // which table to show: the basic figures or one of the detailed ones, one at a time (they used to be a table
                        // and four folds stacked under it, which pushed everything below off the panel)
                        let metric_id = egui::Id::new("tran_metric");
                        let mut metric: usize = ui.data_mut(|d| *d.get_persisted_mut_or_insert_with(metric_id, || if power.iter().any(|p| !p.is_empty()) { 4 } else { 0 }));
                        if let Some(t) = tab_request.take() {
                            metric = t.min(5);
                        }
                        ui.add_space(crate::theme::SPACE_S);
                        let tabs = crate::widgets::segment_bar(ui, &[("基本", None), ("ひずみ", None), ("ステップ", None), ("負荷急変", None), ("電力", None), ("音で聴く", None)], Some(metric));
                        let tips = [
                            "平均・実効値・最小・最大・周波数など、表示している範囲の基本の値",
                            "ひずみ率 (THD): 正弦波がどれだけゆがんだか",
                            "ステップ応答の指標: 0 から一定の値に落ち着く波形の、立ち上がり・行き過ぎ・整定の時間",
                            "負荷の急変 (落ち込みと戻り): 負荷を急に変えたときの電圧の落ち込みと、戻るまでの時間",
                            "電力と効率: 入力と出力の平均電力と効率、損失",
                            "音で聴く: 選んだ信号を音にして鳴らす・WAV で保存する",
                        ];
                        for (k, (tab, tip)) in tabs.into_iter().zip(tips).enumerate() {
                            if tab.clicked() {
                                metric = k;
                            }
                            tab.on_hover_text(i18n::tr(tip));
                        }
                        ui.data_mut(|d| d.insert_persisted(metric_id, metric));
                        ui.add_space(crate::theme::SPACE_S);
                        // mean and AC RMS (= noise / ripple amplitude) over the visible window
                        let (w0, w1) = if *spectrum {
                            (parse_value(spec_t0).unwrap_or(0.0), parse_value(spec_t1).unwrap_or(f64::MAX))
                        } else {
                            st.x
                        };
                        // one column per selected signal, one row per figure (so the narrow panel reads as a table)
                        let stats: Vec<_> = order
                            .iter()
                            .filter(|n| selected.contains(**n))
                            .take(6)
                            .filter_map(|name| {
                                let sg = res.signal(name)?;
                                let sx = signal_stats(&res.time, &sg.values, w0, w1)?;
                                Some((name.to_string(), sg.unit, sx, wave_measure(&res.time, &sg.values, w0, w1)))
                            })
                            .collect();
                        if metric == 0 && stats.is_empty() {
                            ui.small(i18n::tr("上の一覧で信号を選んでください"));
                        }
                        if metric == 0 && !stats.is_empty() {
                            egui::ScrollArea::horizontal().id_salt("wave_stats").show(ui, |ui| {
                                egui::Grid::new("wave_stats_grid").striped(true).spacing([16.0, 2.0]).show(ui, |ui| {
                                    ui.label("");
                                    // in the colours of the curves
                                    for (name, ..) in &stats {
                                        let k = order.iter().filter(|n| selected.contains(**n)).position(|n| n == name).unwrap_or(0);
                                        ui.label(egui::RichText::new(name).strong().color(crate::plot::series(k)));
                                    }
                                    ui.end_row();
                                    let dash = || "—".to_string();
                                    type Stat<'a> = (String, &'a str, sim_core::Stats, Option<sim_core::WaveMeasure>);
                                    type Column<'a> = (&'a str, &'a str, Box<dyn Fn(&Stat<'_>) -> String + 'a>);
                                    // a ripple or swing a million times smaller than the signal is the solver's rounding, not the
                                    // circuit: show it as 0 (a steady 12 V read "AC実効値 0.04441pV")
                                    let size = |s: &Stat<'_>| s.3.as_ref().map_or(0.0, |m| m.min.abs().max(m.max.abs())).max(s.2.mean.abs());
                                    let small = |x: f64, s: &Stat<'_>| eng(if x.abs() <= size(s) * 1e-6 { 0.0 } else { x }, s.1);
                                    let rows: [Column; 8] = [
                                        ("平均", "表示範囲の平均値です", Box::new(|s| eng(s.2.mean, s.1))),
                                        ("AC実効値", "平均を引いた交流分の実効値 (ノイズ・リップルの大きさ)", Box::new(move |s| small(s.2.rms_ac, s))),
                                        ("最小", "表示中の範囲での最小値です。ズームすると、見ている部分だけの値になります", Box::new(|s| s.3.as_ref().map_or_else(dash, |m| eng(m.min, s.1)))),
                                        ("最大", "表示中の範囲での最大値です。ズームすると、見ている部分だけの値になります", Box::new(|s| s.3.as_ref().map_or_else(dash, |m| eng(m.max, s.1)))),
                                        ("振幅 (p-p)", "最大と最小の差です", Box::new(move |s| s.3.as_ref().map_or_else(dash, |m| small(m.pp, s)))),
                                        ("周波数", "中間の高さを下から上へ横切る間隔から求めています。2周期以上が範囲に入っているときだけ出ます", Box::new(|s| s.3.as_ref().and_then(|m| m.freq).map_or_else(dash, |f| eng(f, "Hz")))),
                                        ("周期", "周波数の逆数です", Box::new(|s| s.3.as_ref().and_then(|m| m.freq).map_or_else(dash, |f| eng(1.0 / f, "s")))),
                                        ("デューティ比", "1周期のうち、中間の高さより上にいる時間の割合です", Box::new(|s| s.3.as_ref().and_then(|m| m.duty).map_or_else(dash, |d| format!("{:.1} %", d * 100.0)))),
                                    ];
                                    for (label, tip, f) in rows.iter() {
                                        let cells: Vec<String> = stats.iter().map(f).collect();
                                        // a row with nothing to show for any signal (no frequency, no duty) is left out
                                        if cells.iter().all(|c| c == "—") {
                                            continue;
                                        }
                                        ui.label(i18n::tr(label)).on_hover_text(i18n::tr(tip));
                                        for c in cells {
                                            ui.label(c);
                                        }
                                        ui.end_row();
                                    }
                                });
                            });
                        }
                        if metric == 1 {
                        ui.vertical(|ui| {
                            ui.horizontal(|ui| {
                                ui.label(i18n::tr("基本周波数"));
                                ui.add(egui::TextEdit::singleline(thd_f0).hint_text(i18n::tr("自動")).desired_width(60.0)).on_hover_text(i18n::tr("入力の正弦波の周波数 (例 1k)。空欄なら波形から自動で見つけます。範囲は、ちょうど整数周期ぶんに切って計算します"));
                            });
                            ui.small(if *spectrum { i18n::tr("スペクトルの「解析範囲」の時間で計算します") } else { i18n::tr("いま表示している時間の範囲で計算します。立ち上がりを除いて、数周期〜数十周期が入るようにします") });
                            let f0 = if thd_f0.trim().is_empty() { None } else { parse_value(thd_f0) };
                            if f0.is_none() && !thd_f0.trim().is_empty() {
                                ui.colored_label(crate::theme::error(), i18n::tr("基本周波数を数値で入力してください (例: 1k)"));
                            } else {
                                let mut results = vec![];
                                let mut failed = vec![];
                                for name in order.iter().filter(|n| selected.contains(**n)).take(3) {
                                    let Some(sg) = res.signal(name).filter(|s| s.unit == "V") else { continue };
                                    match sim_core::thd(&res.time, &sg.values, f0, w0, w1, 10) {
                                        Ok(t) => results.push((name.to_string(), t)),
                                        Err(why) => failed.push(format!("{name}: {why}")),
                                    }
                                }
                                if !results.is_empty() {
                                    egui::Grid::new("thd_grid").striped(true).spacing([16.0, 2.0]).show(ui, |ui| {
                                        ui.label("");
                                        for (name, _) in &results {
                                            ui.strong(name);
                                        }
                                        ui.end_row();
                                        let pct = |r: f64| if r >= 0.01 { format!("{:.2} %", r * 100.0) } else { format!("{:.4} %", r * 100.0) };
                                        let rows: [(&str, &str, Box<dyn Fn(&sim_core::Thd) -> String>); 5] = [
                                            ("基本周波数", "基本波の周波数です", Box::new(|t| eng(t.f0, "Hz"))),
                                            ("THD", "全高調波ひずみ率: 2次以上の高調波を二乗して足した平方根 ÷ 基本波の振幅。小さいほど元の正弦波に近く、オーディオアンプなら 0.1% 以下が目安です", Box::new(|t| format!("{} ({:.1} dB)", pct(t.thd), 20.0 * t.thd.max(1e-12).log10()))),
                                            ("THD+N", "高調波に、ノイズや他の成分も足したもの (基本波以外のすべて ÷ 基本波)", Box::new(|t| pct(t.thd_n))),
                                            ("2次", "基本周波数の2倍の成分 (基本波との比)。波の上下が非対称にゆがむと出ます", Box::new(|t| format!("{:.1} dB", 20.0 * (t.harmonics[1].amp / t.fundamental()).max(1e-12).log10()))),
                                            ("3次", "基本周波数の3倍の成分 (基本波との比)。波の頭が上下とも削られる (クリップ) と出ます", Box::new(|t| format!("{:.1} dB", 20.0 * (t.harmonics[2].amp / t.fundamental()).max(1e-12).log10()))),
                                        ];
                                        for (label, tip, f) in rows.iter() {
                                            ui.label(i18n::tr(label)).on_hover_text(i18n::tr(tip));
                                            for (_, t) in &results {
                                                ui.label(f(t));
                                            }
                                            ui.end_row();
                                        }
                                    });
                                    if results.iter().any(|(_, t)| t.points_per_period < 40.0) {
                                        ui.colored_label(crate::theme::warn(), i18n::tr("1周期の波形の点が少なく、点を結ぶ直線のひずみが入っています。過渡解析の「刻み」を小さくして計算し直してください"));
                                    }
                                }
                                for f in &failed {
                                    ui.small(f);
                                }
                            }
                        });
                        }
                        if metric == 2 {
                        ui.vertical(|ui| {
                            ui.small(i18n::tr("0 から始まって一定の値に落ち着く波形用 (電源が 0V→5V に切り替わるなど)"));
                            // one column per signal, one row per figure (same layout as the table above)
                            let mut metrics = vec![];
                            let mut settling = vec![];
                            let mut failed = vec![];
                            for name in order.iter().filter(|n| selected.contains(**n)).take(3) {
                                let Some(sg) = res.signal(name).filter(|s| s.unit == "V") else { continue };
                                match step_metrics(&res.time, &sg.values) {
                                    Ok(m) => {
                                        // how long it takes to stay within a tight band, counted from the moment it starts to move
                                        let step = (m.final_value - m.initial).abs();
                                        let start = res.time.iter().zip(&sg.values).find(|(_, v)| (**v - m.initial).abs() > 0.005 * step).map_or(0.0, |(t, _)| *t);
                                        settling.push(settling_times(&res.time, &sg.values, start, &SETTLE_BANDS).ok());
                                        metrics.push((name.to_string(), m));
                                    }
                                    Err(why) => failed.push(format!("{name}: {why}")),
                                }
                            }
                            if !metrics.is_empty() {
                                egui::Grid::new("step_metrics_grid").striped(true).spacing([16.0, 2.0]).show(ui, |ui| {
                                    let dash = || "—".to_string();
                                    ui.label("");
                                    for (name, _) in &metrics {
                                        ui.strong(name);
                                    }
                                    ui.end_row();
                                    ui.label(i18n::tr("最終値")).on_hover_text(i18n::tr("波形が落ち着いた先の値です"));
                                    for (_, m) in &metrics {
                                        ui.label(eng(m.final_value, "V"));
                                    }
                                    ui.end_row();
                                    ui.label(i18n::tr("立ち上がり")).on_hover_text(i18n::tr("10% から 90% まで変わる時間"));
                                    for (_, m) in &metrics {
                                        ui.label(m.rise_time.map_or_else(dash, |t| eng(t, "s")));
                                    }
                                    ui.end_row();
                                    ui.label(i18n::tr("行き過ぎ")).on_hover_text(i18n::tr("最終値を超えた量。0% なら滑らかに近づいています"));
                                    for (_, m) in &metrics {
                                        ui.label(format!("{:.1} %", m.overshoot_pct));
                                    }
                                    ui.end_row();
                                    ui.label(i18n::tr("整定")).on_hover_text(i18n::tr("10% に達してから ±2% に収まるまでの時間"));
                                    for (_, m) in &metrics {
                                        ui.label(m.settling_time.map_or_else(dash, |t| eng(t, "s")));
                                    }
                                    ui.end_row();
                                    // tighter bands: how long until the waveform is within ±1 %, ±0.1 %, ... of the final value for good
                                    for (k, band) in SETTLE_BANDS.iter().enumerate() {
                                        ui.label(format!("±{} %", (band * 1e5).round() / 1e3)).on_hover_text(i18n::tr("波形が動き始めてから、最終値との差がこの幅 (ステップの大きさに対する割合) に収まって、そのままになるまでの時間です。精密な測定では、この時間だけ待ってから読みます。解析の終わりまでに収まらないときは「—」です"));
                                        for s in &settling {
                                            ui.label(s.as_ref().and_then(|s| s.times[k].1).map_or_else(dash, |t| eng(t, "s")));
                                        }
                                        ui.end_row();
                                    }
                                });
                            }
                            for why in failed {
                                ui.small(why);
                            }
                            if !order.iter().any(|n| selected.contains(*n)) {
                                ui.small(i18n::tr("上の一覧で信号を選んでください"));
                            }
                        });
                        }
                        if metric == 3 {
                        ui.vertical(|ui| {
                            ui.small(i18n::tr("電流源を PULSE にして、負荷を急に変えたとき用。変わる所 (1 回分) だけが入るように拡大してから読みます"));
                            let mut rows = vec![];
                            let mut failed = vec![];
                            for name in order.iter().filter(|n| selected.contains(**n)).take(3) {
                                let Some(sg) = res.signal(name).filter(|s| s.unit == "V") else { continue };
                                match sim_core::load_step(&res.time, &sg.values, st.x.0, st.x.1) {
                                    Ok(m) => rows.push((name.to_string(), m)),
                                    Err(why) => failed.push(format!("{name}: {}", i18n::tr_dyn(&why))),
                                }
                            }
                            // a supply that does not move is not worth a line when another signal has the figures
                            if rows.is_empty() {
                                for f in &failed {
                                    ui.small(f);
                                }
                            }
                            if !rows.is_empty() {
                                egui::Grid::new("load_step_grid").striped(true).spacing([16.0, 2.0]).show(ui, |ui| {
                                    let pct = |d: f64, base: f64| if base.abs() > 1e-12 { format!(" ({:+.2}%)", d / base.abs() * 100.0) } else { String::new() };
                                    ui.label("");
                                    for (name, _) in &rows {
                                        ui.strong(name);
                                    }
                                    ui.end_row();
                                    ui.label(i18n::tr("変わる前")).on_hover_text(i18n::tr("表示している範囲の最初の電圧 (はじめの 1/20 の平均)"));
                                    for (_, m) in &rows {
                                        ui.label(eng(m.before, "V"));
                                    }
                                    ui.end_row();
                                    ui.label(i18n::tr("いちばん離れた所")).on_hover_text(i18n::tr("負荷が変わった直後に、変わる前の電圧からいちばん離れた量。マイナスなら落ち込み、プラスなら跳ね上がりです。出力のコンデンサを大きくするか、ESR の小さいものにすると小さくなります"));
                                    for (_, m) in &rows {
                                        ui.label(format!("{}{}", eng(m.excursion(), "V"), pct(m.excursion(), m.before)));
                                    }
                                    ui.end_row();
                                    ui.label(i18n::tr("落ち着いた先")).on_hover_text(i18n::tr("表示している範囲の最後の電圧 (おわりの 1/10 の平均) と、変わる前との差。負荷で電圧がどれだけ動くか (ロードレギュレーション) です"));
                                    for (_, m) in &rows {
                                        ui.label(format!("{}{}", eng(m.after, "V"), pct(m.after - m.before, m.before)));
                                    }
                                    ui.end_row();
                                    ui.label(i18n::tr("戻るまで")).on_hover_text(i18n::tr("電圧が動き始めてから、落ち着いた先との差が、いちばん離れた量の 1/10 以内に収まって、そのままになるまでの時間です。範囲の終わりまでに収まらないときは「—」です"));
                                    for (_, m) in &rows {
                                        ui.label(m.recovery.map_or_else(|| "—".to_string(), |t| eng(t, "s")));
                                    }
                                    ui.end_row();
                                });
                            }
                        });
                        }
                        if metric == 4 {
                            power_ui::power_ui(ui, res, &order, st.x, power);
                        }
                        if metric == 5 {
                            audio_ui::audio_ui(ui, res, &order, st.x);
                        }
                        // measured readings on top: used less often than the figures, so it comes last
                        {
                            let volts: Vec<&str> = order.iter().copied().filter(|n| res.signal(n).is_some_and(|s| s.unit == "V")).collect();
                            let shown: Vec<&str> = order.iter().copied().filter(|n| selected.contains(*n)).collect();
                            let sim = |name: &str| res.signal(name).map(|sg| (res.time.clone(), sg.values.clone()));
                            bench_data::bench_controls(ui, bench, bench_ui, false, &volts, &shown, &sim);
                        }
                        });
                    });
                    let (rect, _) = ui.allocate_exact_size(ui.available_size(), Sense::hover());
                    if *spectrum {
                        let (Some(t0), Some(t1)) = (parse_value(spec_t0), parse_value(spec_t1)) else {
                            ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, i18n::tr("解析範囲を数値で入力してください"), FontId::proportional(14.0), crate::theme::error());
                            return;
                        };
                        let key = format!("{t0:e}|{t1:e}|{selected:?}");
                        if spec_cache.as_ref().map(|c| &c.0) != Some(&key) {
                            let list: Vec<(String, Spectrum)> = order
                                .iter()
                                .filter(|n| selected.contains(**n))
                                .filter_map(|n| res.signal(n).and_then(|sg| fft_spectrum(&res.time, &sg.values, t0, t1)).map(|sp| (n.to_string(), sp)))
                                .collect();
                            *spec_plot = list.first().map(|(_, sp)| PlotState::log(sp.freq[0], *sp.freq.last().unwrap()));
                            *spec_cache = Some((key, list));
                        }
                        let list = &spec_cache.as_ref().unwrap().1;
                        let (Some(sp_state), false) = (spec_plot.as_mut(), list.is_empty()) else {
                            ui.painter().rect_filled(rect, 0.0, Color32::from_rgb(18, 22, 18));
                            ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, i18n::tr("左の一覧から信号を選んでください (範囲が不正な場合も表示されません)"), FontId::proportional(14.0), Color32::from_gray(150));
                            return;
                        };
                        let dbs: Vec<Vec<f64>> = list.iter().map(|(_, sp)| sp.amp.iter().map(|a| 20.0 * a.max(1e-12).log10()).collect()).collect();
                        let traces: Vec<Trace> = list
                            .iter()
                            .zip(&dbs)
                            .enumerate()
                            .map(|(k, ((n, sp), db))| Trace { name: n, color: crate::plot::series(k), t: &sp.freq, v: db, dots: false })
                            .collect();
                        // the amplitude itself (peak volts) on a log scale: the curve is dB with 0 dB = 1 V
                        let style = Style { unit: " dB", x_unit: "Hz", x_name: "f", plain_y: true, db_ref: Some((1.0, "V")) };
                        plot::draw_group(ui, rect, egui::Id::new("spectrum"), &traces, sp_state, 0, &style, true);
                        return;
                    }
                    if *logic {
                        let names: Vec<&str> = order.iter().copied().filter(|n| selected.contains(*n) && res.signal(n).is_some_and(|s| s.unit == "V")).collect();
                        if names.is_empty() {
                            ui.painter().rect_filled(rect, 0.0, Color32::from_rgb(18, 22, 18));
                            ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, i18n::tr("左の一覧から電圧の信号を選んでください (デジタル表示は電圧だけ)"), FontId::proportional(14.0), Color32::from_gray(150));
                            return;
                        }
                        let vals: Vec<&[f64]> = names.iter().filter_map(|n| res.signal(n)).map(|s| s.values.as_slice()).collect();
                        let vcc = parse_value(logic_vcc).filter(|v| *v > 0.0).unwrap_or_else(|| crate::logic_plot::guess_vcc(&vals));
                        let group = ui.data_mut(|d| *d.get_persisted_mut_or_insert_with(egui::Id::new("logic_group_buses"), || true));
                        let lanes = if group { crate::logic_plot::lanes(&names) } else { names.iter().map(|n| crate::logic_plot::Lane::Bit(n.to_string())).collect() };
                        let open_id = egui::Id::new("logic_open_buses");
                        let mut open: Vec<String> = ui.data_mut(|d| d.get_temp(open_id)).unwrap_or_default();
                        let rows = crate::logic_plot::rows(&lanes, &open);
                        let signals: Vec<(&str, &[f64])> = names.iter().zip(&vals).map(|(n, v)| (*n, *v)).collect();
                        let marks = timing_marks(&res.timing);
                        // many lanes scroll inside the plot's place
                        ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
                            egui::ScrollArea::vertical().id_salt("logic_lanes").auto_shrink([false, false]).show(ui, |ui| {
                                let h = crate::logic_plot::height(rows.len()).max(rect.height());
                                let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), h), Sense::hover());
                                crate::logic_plot::draw(ui, r, egui::Id::new("logic"), &res.time, &rows, &mut open, &signals, crate::logic_plot::thresholds(vcc), *logic_radix, &marks, st);
                            });
                        });
                        ui.data_mut(|d| d.insert_temp(open_id, open));
                        return;
                    }
                    // traces per unit group, colours assigned in list order
                    let mut groups: [Vec<Trace>; 4] = [vec![], vec![], vec![], vec![]];
                    let mut k = 0;
                    for name in &order {
                        if !selected.contains(*name) {
                            continue;
                        }
                        if let Some(sg) = res.signal(name) {
                            let g = unit_group(sg.unit);
                            groups[g].push(Trace { name: &sg.name, color: crate::plot::series(k), t: &res.time, v: &sg.values, dots: false });
                            k += 1;
                        }
                    }
                    // kept "before" waveforms go first, so they are painted behind the live ones
                    if let Some(gh) = ghost.as_ref() {
                        for gs in gh.sigs.iter().rev() {
                            let Some(k) = order.iter().filter(|n| selected.contains(**n)).position(|n| *n == gs.base) else { continue };
                            if !groups[gs.group].is_empty() {
                                groups[gs.group].insert(0, Trace { name: &gs.name, color: plot::ghost_color(crate::plot::series(k)), t: &gh.x, v: &gs.v, dots: false });
                            }
                        }
                    }
                    // bench recordings over the voltages, in the colour of the signal they are compared with
                    let shown: Vec<&str> = order.iter().copied().filter(|n| selected.contains(*n)).collect();
                    let shifted: Vec<Vec<f64>> = bench.iter().map(|c| c.shifted_x()).collect();
                    for (c, x) in bench.iter().zip(&shifted) {
                        groups[0].push(Trace { name: &c.name, color: bench_data::bench_color(&shown, &c.signal), t: x, v: &c.y, dots: c.x.len() <= 60 });
                    }
                    let used: Vec<usize> = (0..4).filter(|g| !groups[*g].is_empty()).collect();
                    if used.is_empty() {
                        ui.painter().rect_filled(rect, 0.0, Color32::from_rgb(18, 22, 18));
                        ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, i18n::tr("左の一覧から波形を選んでください"), FontId::proportional(14.0), Color32::from_gray(150));
                    }
                    let h = rect.height() / used.len().max(1) as f32;
                    for (n, g) in used.iter().enumerate() {
                        let sub = Rect::from_min_size(Pos2::new(rect.left(), rect.top() + h * n as f32), Vec2::new(rect.width(), h - 2.0));
                        let style = Style { unit: ["V", "A", "W", "°C"][*g], x_unit: "s", x_name: "t", plain_y: false, db_ref: None };
                        plot::draw_group(ui, sub, egui::Id::new(("wave", *g)), &groups[*g], st, *g, &style, n + 1 == used.len());
                    }
                });
            }
        }
        if start_probe {
            self.start_probe();
        }
        if longer && let Some((tstop, _)) = self.tran_times() {
            self.tran_tstop = sim_core::format_value(tstop * 10.0);
            self.start_tran();
        }
        if close {
            self.tran = None;
        }
    }
}

/// The moments a part goes past its rating (a kickback, a chattering contact): one line each, "見る" puts the waveform on it.
fn peak_lines(ui: &mut egui::Ui, peaks: &[sim_core::tran_ratings::PeakIssue], st: &mut PlotState, selected: &mut BTreeSet<String>) {
    let over = peaks.iter().filter(|p| p.level == sim_core::RatingLevel::Over).count();
    let title = if over > 0 { i18n::trf!("⚠ 一瞬だけ定格を超える部品 ({over})") } else { i18n::tr("⚠ 一瞬だけ定格に近づく部品").to_string() };
    egui::CollapsingHeader::new(egui::RichText::new(title).color(if over > 0 { crate::theme::error() } else { crate::theme::warn() })).id_salt("tran_peaks").default_open(true).show(ui, |ui| {
        for p in peaks {
            ui.horizontal_wrapped(|ui| {
                let color = if p.level == sim_core::RatingLevel::Over { crate::theme::error() } else { crate::theme::warn() };
                if ui.small_button(i18n::tr("見る")).on_hover_text(i18n::tr("波形をいちばん大きい瞬間に拡大し、測定カーソル A を置き、その電圧を波形に出します")).clicked() {
                    let span = (st.full_x.1 - st.full_x.0).max(1e-12);
                    let w = (span * 0.02).max(1e-9);
                    st.x = ((p.t_peak - w).max(st.full_x.0), (p.t_peak + 4.0 * w).min(st.full_x.1));
                    st.cursors[0] = Some(p.t_peak);
                    st.auto_y = [true; 4];
                    if let Some(sg) = &p.signal {
                        selected.insert(sg.clone());
                    }
                }
                ui.colored_label(color, i18n::tr_dyn(&p.message)).on_hover_text(i18n::tr_dyn(&p.hint));
            });
        }
        crate::icons::help_small(ui, "一瞬だけの定格の超え", "過渡解析の波形の各時刻で、トランジスタの Vce・Vds とダイオードの逆電圧を最大定格と、電流を定格と、IC のピンをその時の電源と GND と比べます (多くの IC は GND − 0.5 V 〜 電源 + 0.5 V)。コイルを切った瞬間の逆起電力や、接点のばたつき (チャタリング) のたびのはね上がりは、DC動作点の定格のチェックには出ません。回数は、限度を超えた別々の回数です。接点のばたつきは、押しボタン・スライドスイッチの「接点の動き」で入れられます");
    });
}

/// The timing violations as marks for the digital view: each time, with what happened.
fn timing_marks(r: &sim_core::TimingReport) -> Vec<(f64, String)> {
    let mut out: Vec<(f64, String)> = vec![];
    for v in &r.violations {
        let what = match v.kind {
            sim_core::TimingKind::Setup => i18n::tr("セットアップ時間が足りない"),
            sim_core::TimingKind::Hold => i18n::tr("ホールド時間が足りない"),
            sim_core::TimingKind::PulseWidth => i18n::tr("クロックのパルスが短すぎる"),
        };
        let text = i18n::trf!("{}: {} (いちばん短くて {}、必要なのは {})", v.cell, what, sim_core::format_time(v.worst_margin), sim_core::format_time(v.required));
        out.extend(v.times.iter().map(|t| (*t, text.clone())));
    }
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
    out
}

/// The plot group of a transient signal by its unit: voltages, currents, powers (`P(Q1)`), junction temperatures (`T(Q1)`, a run
/// with the transistors' heat), each with its own axis.
pub(super) fn unit_group(unit: &str) -> usize {
    match unit {
        "V" => 0,
        "W" => 2,
        "°C" => 3,
        _ => 1,
    }
}

/// `OUT,P(Q1),V(A)` split at the commas outside the brackets.
fn split_signals(list: &str) -> Vec<&str> {
    let (mut out, mut depth, mut from) = (vec![], 0i32, 0);
    for (i, c) in list.char_indices() {
        match c {
            '(' => depth += 1,
            ')' => depth -= 1,
            ',' if depth == 0 => {
                out.push(list[from..i].trim());
                from = i + 1;
            }
            _ => {}
        }
    }
    out.push(list[from..].trim());
    out.into_iter().filter(|s| !s.is_empty()).collect()
}
