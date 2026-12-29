//! Which waveform viewer is open, and the "recompute on change" mode.

use super::*;

/// Every graph, in the order of their tabs.
const ALL_WAVES: [WaveMode; 17] = [
    WaveMode::Tran, WaveMode::Ac, WaveMode::Noise, WaveMode::Impedance, WaveMode::Sweep, WaveMode::Param, WaveMode::Mc, WaveMode::Sens, WaveMode::Locus,
    WaveMode::Settle, WaveMode::SupplyPlan, WaveMode::Soa, WaveMode::Inrush, WaveMode::FilterRes, WaveMode::Antires, WaveMode::HeatTran, WaveMode::Fault,
];

impl SchEditor {
    pub fn has_wave(&self) -> bool {
        // (the results are of the circuit under the drawing)
        if self.drawing_model() {
            return false;
        }
        self.has_wave_of(self.wave_mode)
    }

    /// Whether the graph `mode` has something to show.
    fn has_wave_of(&self, mode: WaveMode) -> bool {
        match mode {
            WaveMode::Tran => self.tran.is_some(),
            WaveMode::Ac => self.ac.is_some(),
            WaveMode::Noise => self.noise.is_some(),
            WaveMode::Impedance => self.z.is_some(),
            WaveMode::Sweep => self.sweep.is_some(),
            WaveMode::Mc => self.mc.is_some(),
            WaveMode::Sens => self.sens.is_some(),
            WaveMode::Param => self.param.is_some(),
            WaveMode::Fault => self.fault_ui.wave.is_some(),
            WaveMode::Locus => self.locus.is_some(),
            WaveMode::Inrush => self.inrush.open && matches!(self.inrush.view, Some(Ok(_))),
            WaveMode::FilterRes => self.filter_res.has_curves(),
            WaveMode::Antires => self.antires.has_curves(),
            WaveMode::Settle => self.settle.has_curves(),
            WaveMode::SupplyPlan => self.supply_plan.has_curves(),
            WaveMode::Soa => self.soa.has_curves(),
            WaveMode::HeatTran => self.heat.tran_open && matches!(self.heat.tran, Some(Ok(_))),
        }
    }

    /// The name of a graph on its tab, and its key in `made` (what it was made from).
    fn wave_tab(&self, mode: WaveMode) -> (&'static str, &'static str) {
        match mode {
            WaveMode::Tran => ("過渡", "tran"),
            WaveMode::Ac => match &self.ac {
                Some(a) if a.loop_run => ("ループゲイン", "ac"),
                Some(a) if a.psrr_run => ("PSRR", "ac"),
                Some(a) if a.cmrr_run => ("CMRR", "ac"),
                Some(a) if a.pz_run => ("極と零", "ac"),
                _ => ("AC", "ac"),
            },
            WaveMode::Noise => ("ノイズ", "noise"),
            WaveMode::Impedance => ("インピーダンス", "impedance"),
            WaveMode::Sweep => ("スイープ", "sweep"),
            WaveMode::Mc => ("ばらつき", "mc"),
            WaveMode::Sens => ("感度", "sens"),
            WaveMode::Param => ("値を振る", "param"),
            WaveMode::Fault => ("故障", "faultwave"),
            WaveMode::Locus => ("根軌跡", "rootlocus"),
            WaveMode::Inrush => ("突入電流", "inrush"),
            WaveMode::FilterRes => ("フィルタ", "filterres"),
            WaveMode::Antires => ("反共振", "antires"),
            WaveMode::Settle => ("効率", "curve"),
            WaveMode::SupplyPlan => ("検証プラン", "supplyplan"),
            WaveMode::Soa => ("SOA", "soa"),
            WaveMode::HeatTran => ("温度", "heattran"),
        }
    }

    /// The graphs that are kept, in the order of `ALL_WAVES`.
    fn kept_waves(&self) -> Vec<WaveMode> {
        ALL_WAVES.iter().copied().filter(|m| self.has_wave_of(*m)).collect()
    }

    /// With two graphs or more: a tab for each, to go back to one without running it again. One made of another circuit than the
    /// graph shown says so (▲), so that two results of different circuits are not read as one.
    fn wave_tabs(&mut self, ui: &mut egui::Ui) {
        let kept = self.kept_waves();
        if kept.len() < 2 {
            return;
        }
        let circuit = |e: &Self, m: WaveMode| e.made.get(e.wave_tab(m).1).map(|x| x.circuit);
        let now = circuit(self, self.wave_mode);
        ui.horizontal_wrapped(|ui| {
            for m in kept {
                let name = i18n::tr(self.wave_tab(m).0);
                let other = circuit(self, m).zip(now).is_some_and(|(a, b)| a != b);
                let (text, tip) = if other {
                    (format!("▲ {name}"), i18n::tr("このグラフに切り替えます。いま出ているグラフとは、別の回路 (変える前か後) のときの結果です"))
                } else {
                    (name.to_string(), i18n::tr("計算した結果が残っています。押すと、このグラフに切り替えます (計算し直しません)"))
                };
                if ui.selectable_label(self.wave_mode == m, text).on_hover_text(tip).clicked() {
                    self.wave_mode = m;
                }
            }
        });
    }

    /// Bottom panel: the waveform viewer for the most recent analysis.
    pub fn wave_panel(&mut self, ui: &mut egui::Ui) {
        self.wave_tabs(ui);
        self.wave_body(ui);
        // the signal under the pointer in the list: the canvas, drawn after this panel, lights it
        self.wave_peek = ui.data_mut(|d| d.remove_temp::<String>(peek_id()));
        // the graph was closed (×): the next one that is kept, as the tabs of a browser do
        if !self.has_wave()
            && let Some(m) = self.kept_waves().first()
        {
            self.wave_mode = *m;
        }
        if plot::help_asked(ui) {
            self.help_request = Some(crate::help::HelpTab::Waveform);
        }
    }

    fn wave_body(&mut self, ui: &mut egui::Ui) {
        match self.wave_mode {
            WaveMode::Tran => self.tran_wave_panel(ui),
            WaveMode::Ac => self.ac_wave_panel(ui),
            WaveMode::Noise => self.noise_wave_panel(ui),
            WaveMode::Impedance => self.z_wave_panel(ui),
            WaveMode::Sweep => self.sweep_wave_panel(ui),
            WaveMode::Mc => self.mc_wave_panel(ui),
            WaveMode::Sens => self.sens_wave_panel(ui),
            WaveMode::Param => self.param_wave_panel(ui),
            WaveMode::Fault => self.fault_wave_panel(ui),
            WaveMode::Locus => self.locus_wave_panel(ui),
            WaveMode::Inrush => self.inrush_wave_panel(ui),
            WaveMode::FilterRes => self.filter_res_wave_panel(ui),
            WaveMode::Antires => self.antires_wave_panel(ui),
            WaveMode::Settle => self.settle_wave_panel(ui),
            WaveMode::SupplyPlan => self.supply_plan_wave_panel(ui),
            WaveMode::Soa => self.soa_wave_panel(ui),
            WaveMode::HeatTran => self.heat_tran_wave_panel(ui),
        }
    }

    /// With "自動で再計算" on, redo the analysis that is on screen after the circuit changed,
    /// keeping the signals and zoom the user had chosen.
    pub(super) fn live_update(&mut self) {
        if !self.live {
            return;
        }
        if self.sch == self.live_snap {
            return;
        }
        // a heavy circuit is not redone every frame while a slider moves: wait about as long as the last run took (the
        // changes pile up in `sch`, so the last value is always drawn in the end)
        if self.live_cost > LIVE_CHEAP && self.live_last.is_some_and(|t| t.elapsed().as_secs_f64() < self.live_cost * 1.5) {
            self.live_waiting = true;
            return;
        }
        self.live_waiting = false;
        let started = std::time::Instant::now();
        // the first change after a pause keeps the picture it replaces as the faint "before" curve
        // (the very first call only takes the snapshot of the sheet: nothing was moved yet)
        let keep_before = self.live_ghost && self.live_snap != Schematic::default() && self.live_last.is_none_or(|t| t.elapsed().as_secs_f64() > 0.6);
        let before = if !keep_before {
            None
        } else {
            match self.wave_mode {
                WaveMode::Tran => self.tran.as_ref().and_then(tran_ghost),
                WaveMode::Ac => self.ac.as_ref().and_then(ac_ghost),
                _ => None,
            }
        };
        self.live_snap = self.sch.clone();
        // a value that does not converge must not wipe the picture: the last good result stays, with the reason
        let mut failed: Option<String> = None;
        let made = self.made.clone();
        if self.dc.is_some() {
            let old = self.dc.take();
            self.run_dc();
            if let (Some(o), Some(n)) = (old, self.dc.as_ref())
                && o.outcome.is_ok()
                && let Err(msgs) = &n.outcome {
                    failed = Some(format!("DC解析: {}", msgs.first().cloned().unwrap_or_default()));
                    self.dc = Some(o);
                    self.made.extend(made.get_key_value("dc").map(|(k, m)| (*k, m.clone())));
                }
        }
        match self.wave_mode {
            WaveMode::Tran if self.tran.is_some() => {
                let old = self.tran.take();
                self.run_tran();
                if let (Some(o), Some(n)) = (old, self.tran.as_mut())
                    && o.outcome.is_ok() {
                        if let Err(msgs) = &n.outcome {
                            failed = Some(format!("過渡解析: {}", msgs.first().cloned().unwrap_or_default()));
                            self.tran = Some(o);
                            self.made.extend(made.get_key_value("tran").map(|(k, m)| (*k, m.clone())));
                        } else {
                            n.selected = o.selected;
                            n.plot = o.plot;
                            n.spectrum = o.spectrum;
                            n.spec_t0 = o.spec_t0;
                            n.spec_t1 = o.spec_t1;
                            n.spec_plot = o.spec_plot;
                            n.ghost = before.or(o.ghost);
                            n.power = o.power;
                            n.logic = o.logic;
                            n.logic_vcc = o.logic_vcc;
                            n.logic_radix = o.logic_radix;
                        }
                    }
            }
            // (a loop gain measured on the switching circuit takes seconds: redone by hand)
            WaveMode::Ac if self.ac.as_ref().is_some_and(|a| !(a.loop_run && self.fra_on())) => {
                let old = self.ac.take();
                if old.as_ref().is_some_and(|o| o.loop_run) {
                    self.run_loop();
                } else if old.as_ref().is_some_and(|o| o.pz_run) {
                    self.run_pz();
                } else if old.as_ref().is_some_and(|o| o.psrr_run) {
                    self.run_psrr();
                } else if old.as_ref().is_some_and(|o| o.cmrr_run) {
                    self.run_cmrr();
                } else {
                    self.run_ac();
                }
                if let (Some(o), Some(n)) = (old, self.ac.as_mut())
                    && o.outcome.is_ok() {
                        if let Err(msgs) = &n.outcome {
                            failed = Some(format!("AC解析: {}", msgs.first().cloned().unwrap_or_default()));
                            self.ac = Some(o);
                            self.made.extend(made.get_key_value("ac").map(|(k, m)| (*k, m.clone())));
                        } else {
                            n.selected = o.selected;
                            n.plot = o.plot;
                            n.ghost = before.or(o.ghost);
                        }
                    }
            }
            _ => {}
        }
        self.live_cost = started.elapsed().as_secs_f64();
        self.live_last = Some(std::time::Instant::now());
        if let Some(why) = failed {
            self.status = format!("この値では計算が収束しませんでした。直前の結果を表示しています (原因: {why})。スライダーの「幅」を「細かい」にするか、値を戻してみてください");
        }
    }
}

/// A run shorter than this (seconds) is redone on every change; a longer one is paced.
const LIVE_CHEAP: f64 = 0.05;

/// The selected curves of a transient result as the faint "before" curves.
fn tran_ghost(v: &TranView) -> Option<Ghost> {
    let res = v.outcome.as_ref().ok()?;
    let sigs: Vec<GhostSig> = res
        .signals
        .iter()
        .filter(|sg| v.selected.contains(&sg.name))
        .map(|sg| GhostSig { base: sg.name.clone(), name: format!("{} (前)", sg.name), group: super::tran::unit_group(sg.unit), v: sg.values.clone() })
        .collect();
    (!sigs.is_empty()).then(|| Ghost { x: res.time.clone(), sigs })
}

/// The selected curves of an AC result (magnitude and phase) as the faint "before" curves.
fn ac_ghost(v: &AcView) -> Option<Ghost> {
    let res = v.outcome.as_ref().ok()?;
    let mut sigs = vec![];
    for sg in res.signals.iter().filter(|sg| v.selected.contains(&sg.name)) {
        let name = format!("{} (前)", sg.name);
        sigs.push(GhostSig { base: sg.name.clone(), name: name.clone(), group: 0, v: sg.db() });
        sigs.push(GhostSig { base: sg.name.clone(), name, group: 1, v: sg.phase_deg() });
    }
    (!sigs.is_empty()).then(|| Ghost { x: res.freq.clone(), sigs })
}

/// Where `signal_list` leaves the signal under the pointer for `wave_panel` (`SchEditor::wave_peek`).
fn peek_id() -> egui::Id {
    egui::Id::new("signal_peek")
}

/// 0 voltages, 1 currents, 2 powers, by the name ("I(R1)", "P(Q1)").
fn signal_kind(name: &str) -> usize {
    if name.starts_with("I(") || name.starts_with("I ") {
        1
    } else if name.starts_with("P(") {
        2
    } else {
        0
    }
}

/// One name of `signal_list`, exactly `size`: drawn here because a `Button` grows by its outline and by its text, so that a chosen
/// one stood out of the row by a pixel. `colour`: of its curve, when it is chosen.
fn signal_cell(ui: &mut egui::Ui, size: egui::Vec2, text: &str, colour: Option<Color32>) -> egui::Response {
    let (rect, r) = ui.allocate_exact_size(size, Sense::click());
    r.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Checkbox, ui.is_enabled(), colour.is_some(), text));
    let look = ui.style().interact(&r);
    let (fill, stroke, ink) = match colour {
        Some(c) => (c.gamma_multiply(if r.hovered() { 0.32 } else { 0.2 }), Stroke::new(1.0, c.gamma_multiply(0.7)), c),
        None => (look.weak_bg_fill, look.bg_stroke, look.text_color()),
    };
    ui.painter().rect(rect, 4.0, fill, stroke, egui::StrokeKind::Inside);
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_string(), egui::TextStyle::Button.resolve(ui.style()), ink);
    job.wrap = egui::text::TextWrapping { max_width: size.x - 8.0, max_rows: 1, break_anywhere: true, overflow_character: Some('…') };
    let g = ui.painter().layout_job(job);
    ui.painter().galley(rect.center() - g.size() / 2.0, g, ink);
    r
}

/// The signals to draw, picked by a click on a name. One kind at a time (voltages, currents, powers, with how many are chosen), the
/// names in columns of one width and in an order that stays: a click moves nothing under the pointer. A chosen name has its curve's
/// colour (its place among the chosen, in `order`), so the plot and the list agree. A right click leaves that signal alone. The one
/// under the pointer is lit on the sheet (`SchEditor::wave_peek`), so that "N$3" can be told without a name of its own.
pub(super) fn signal_list(ui: &mut egui::Ui, id: &str, order: &[&str], selected: &mut BTreeSet<String>) {
    let count = |k: usize| order.iter().filter(|n| signal_kind(n) == k).count();
    let kinds: Vec<usize> = (0..3).filter(|k| count(*k) > 0).collect();
    let kind_id = egui::Id::new(("signal_kind", id));
    let mut kind: usize = ui.data_mut(|d| d.get_temp(kind_id)).filter(|k| kinds.contains(k)).or_else(|| kinds.first().copied()).unwrap_or(0);
    if kinds.len() > 1 {
        let names: Vec<String> = kinds
            .iter()
            .map(|k| {
                let on = order.iter().filter(|n| signal_kind(n) == *k && selected.contains(**n)).count();
                format!("{} {on}/{}", i18n::tr(["電圧", "電流", "電力"][*k]), count(*k))
            })
            .collect();
        let items: Vec<(&str, Option<&str>)> = names.iter().map(|n| (n.as_str(), None)).collect();
        let tips = ["ネットの電圧を選びます。数字は「選んだ数 / 全部の数」です", "部品を流れる電流を選びます。数字は「選んだ数 / 全部の数」です", "部品の電力を選びます。数字は「選んだ数 / 全部の数」です"];
        for (k, r) in kinds.iter().zip(crate::widgets::segment_bar(ui, &items, kinds.iter().position(|k| *k == kind))) {
            if r.on_hover_text(i18n::tr(tips[*k])).clicked() {
                kind = *k;
            }
        }
        ui.data_mut(|d| d.insert_temp(kind_id, kind));
    }
    let filter_id = egui::Id::new(("signal_filter", id));
    let mut filter: String = ui.data_mut(|d| d.get_temp(filter_id)).unwrap_or_default();
    if count(kind) > 12 {
        ui.add(egui::TextEdit::singleline(&mut filter).hint_text(i18n::tr("信号の名前で絞り込み (例: OUT)")).desired_width(f32::INFINITY))
            .on_hover_text(i18n::tr("名前の一部を入れると、その文字を含む信号だけが並びます (大文字と小文字は区別しません)"));
        ui.data_mut(|d| d.insert_temp(filter_id, filter.clone()));
    } else {
        filter.clear();
    }
    let needle = filter.trim().to_lowercase();
    // the nets with a name first; the numbered ones (N$3), known only by where they are, after them
    let mut shown: Vec<&str> = order.iter().copied().filter(|n| signal_kind(n) == kind && (needle.is_empty() || n.to_lowercase().contains(&needle))).collect();
    shown.sort_by_key(|n| n.contains("(N$"));
    if shown.is_empty() && !needle.is_empty() {
        ui.weak(i18n::tr("その文字を含む信号はありません"));
        return;
    }
    // columns as wide as the longest name (a very long one is cut, whole in its hover)
    let font = egui::TextStyle::Body.resolve(ui.style());
    let widest = shown.iter().map(|n| ui.painter().layout_no_wrap(i18n::tr_dyn(n).to_string(), font.clone(), Color32::WHITE).size().x).fold(0.0, f32::max);
    const GAP: f32 = 4.0;
    const ROW: f32 = 22.0;
    const LINES: f32 = 5.0;
    egui::ScrollArea::vertical().id_salt(("signal_list", id, kind)).max_height(LINES * (ROW + GAP)).auto_shrink([false, true]).show(ui, |ui| {
        // the room as wide as the bars above; with more rows than show, a little less for the scroll bar
        let fit = |room: f32| (((room + GAP) / (widest + 14.0 + GAP)).floor() as usize).clamp(2, 6);
        let mut room = ui.available_width().floor();
        if shown.len().div_ceil(fit(room)) > LINES as usize {
            room -= 6.0;
        }
        let columns = fit(room);
        // whole pixels, the ones left over to the first columns: every row has the same edges and the last one ends at the room's
        let inner = (room - GAP * (columns - 1) as f32) as usize;
        let width = |k: usize| (inner / columns + usize::from(k < inner % columns)) as f32;
        ui.spacing_mut().item_spacing = egui::vec2(GAP, GAP);
        let mut alone: Option<&str> = None;
        for row in shown.chunks(columns) {
            ui.horizontal(|ui| {
                for (k, name) in row.iter().enumerate() {
                    let on = selected.contains(*name);
                    let colour = on.then(|| crate::plot::series(order.iter().filter(|n| selected.contains(**n)).position(|n| n == name).unwrap_or(0)));
                    // a name made here ("T ループゲイン", "合計") is shown in the screen's language; the key stays the Japanese
                    let r = signal_cell(ui, egui::vec2(width(k), ROW), i18n::tr_dyn(name).as_ref(), colour);
                    if r.contains_pointer() {
                        ui.data_mut(|d| d.insert_temp(peek_id(), name.to_string()));
                    }
                    let r = r.on_hover_text(i18n::trf!("{name}\nクリック = グラフに出す・外す、右クリック = これだけにする。\nマウスを当てている間、回路図でその場所が光ります"));
                    if r.clicked() {
                        if on {
                            selected.remove(*name);
                        } else {
                            selected.insert(name.to_string());
                        }
                    }
                    if r.secondary_clicked() {
                        alone = Some(name);
                    }
                }
            });
        }
        if let Some(n) = alone {
            selected.clear();
            selected.insert(n.to_string());
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The transient and the AC result of one sheet are both kept; closing the shown one brings the other.
    #[test]
    fn a_closed_graph_gives_way_to_the_other_kept_one() {
        let mut e = SchEditor::default();
        e.load_path(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples/rc_lowpass.schjson"));
        e.run_ac();
        e.tran_tstop = "1m".into();
        e.run_tran();
        assert!(e.kept_waves() == [WaveMode::Tran, WaveMode::Ac] && e.wave_mode == WaveMode::Tran);
        assert_eq!(e.made["tran"].circuit, e.made["ac"].circuit, "of one circuit: no ▲");
        e.tran = None;
        let ctx = egui::Context::default();
        let mut f = ctx.run_ui(egui::RawInput::default(), |ui| e.wave_panel(ui));
        f.textures_delta.clear();
        assert!(e.has_wave() && e.wave_mode == WaveMode::Ac);
    }

    /// The voltages of a few nets in the list: a click shows one, another takes it off, a right click leaves it alone, and the one
    /// under the pointer is handed to the sheet. A click does not move the names.
    #[test]
    fn a_click_picks_a_signal_and_a_right_click_leaves_it_alone() {
        let ctx = egui::Context::default();
        let order = ["V(N$1)", "V(A)", "V(B)"];
        let mut selected: BTreeSet<String> = ["V(N$1)".to_string()].into();
        let frame = |selected: &mut BTreeSet<String>, events: Vec<egui::Event>| -> Option<String> {
            let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(300.0, 200.0))), events, ..Default::default() };
            let mut f = ctx.run_ui(input, |ui| signal_list(ui, "t", &order, selected));
            f.textures_delta.clear();
            ctx.data_mut(|d| d.remove_temp(peek_id()))
        };
        // the named nets come first: A is at the top left
        let at = Pos2::new(20.0, 14.0);
        let press = |button, pressed| vec![egui::Event::PointerButton { pos: at, button, pressed, modifiers: Default::default() }];
        frame(&mut selected, vec![]);
        frame(&mut selected, vec![egui::Event::PointerMoved(at)]);
        assert_eq!(frame(&mut selected, vec![]).as_deref(), Some("V(A)"), "under the pointer");
        let click = |selected: &mut BTreeSet<String>, b| {
            frame(selected, press(b, true));
            frame(selected, press(b, false));
        };
        click(&mut selected, egui::PointerButton::Primary);
        assert_eq!(selected.iter().collect::<Vec<_>>(), ["V(A)", "V(N$1)"]);
        click(&mut selected, egui::PointerButton::Secondary);
        assert_eq!(selected.iter().collect::<Vec<_>>(), ["V(A)"]);
        click(&mut selected, egui::PointerButton::Primary);
        assert!(selected.is_empty(), "the same place again takes it off");
    }

    /// The signal under the pointer is found on the sheet: a voltage as its net's wires and pins, a current as its part.
    #[test]
    fn a_peeked_signal_is_found_on_the_sheet() {
        let mut e = SchEditor::default();
        e.load_path(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples/rc_lowpass.schjson"));
        e.wave_peek = Some("V(N$2)".into());
        let net = e.peeked_net().expect("the net");
        assert_eq!((net.name.as_deref(), net.pins.len()), (Some("N$2"), 2));
        assert!(!net.wires.is_empty());
        e.wave_peek = Some("I(R1)".into());
        assert!(e.peeked_net().is_none());
        assert_eq!(e.peeked_part(), Some("R1"));
    }
}
