//! The "沿面距離" window: the pairs of nets whose copper is closer over the board's surface than the voltage between them needs
//! (`pcb_core::creepage`, IEC 60664-1 Table F.4). The voltages come from the schematic's transient run: the window asks for them
//! (`take_creep_request`) and the App hands them over (`run_creepage`). The findings are listed with a "見る" each and marked on the
//! board with the rule check's findings.

use super::*;
use pcb_core::creepage::{CreepReport, CreepSettings, Material};

#[derive(Default)]
pub struct CreepView {
    pub open: bool,
    pub settings: CreepSettings,
    /// The settings the result was found with (the messages say them).
    used: CreepSettings,
    pub result: Option<Result<CreepReport, String>>,
    request: bool,
}

/// The words that start every creepage finding among the rule check's (to take the last ones away before new ones come).
const MARK: &str = "の沿面距離";

impl BoardEditor {
    pub fn open_creepage(&mut self) {
        self.creep.open = true;
    }

    /// Whether the window asked for the check (the App then takes the voltages from the schematic's transient run).
    pub(crate) fn take_creep_request(&mut self) -> bool {
        std::mem::take(&mut self.creep.request)
    }

    /// The check with the schematic's voltages (or why there are none); its findings go to the rule check's list as well.
    pub(crate) fn run_creepage(&mut self, input: Result<pcb_core::creepage::CreepInput, String>) {
        let s = self.creep.settings;
        let r = input.and_then(|i| pcb_core::creepage::check(&self.board, &i, &s));
        self.violations.retain(|v| !v.message.contains(MARK));
        match &r {
            Ok(rep) => {
                self.violations.extend(pcb_core::drc::split_accepted(&self.board, pcb_core::creepage::violations(rep, &s)).0);
                self.status = i18n::trf!("沿面距離: {} 組を測り、{} か所が短い ({})", rep.pairs_checked, rep.findings.len(), s.label());
            }
            Err(e) => self.status = i18n::trf!("沿面距離: {e}"),
        }
        self.creep.used = s;
        self.creep.result = Some(r);
    }

    pub fn creepage_window(&mut self, ctx: &egui::Context) {
        if !self.creep.open {
            return;
        }
        let mut open = true;
        let mut go = None;
        egui::Window::new(i18n::tr("沿面距離")).id(egui::Id::new("creepage_window")).open(&mut open).default_width(460.0).default_pos([(ctx.content_rect().right() - 500.0).max(420.0), 140.0]).show(ctx, |ui| crate::widgets::window_body(ui, |ui| {
            let c = &mut self.creep;
            ui.horizontal(|ui| {
                ui.label(i18n::tr("電圧に対して、銅が近すぎる所を探します"));
                crate::icons::help(ui, "電圧のかかる銅どうしが、基板の表面を伝ってどれだけ離れているかを、電圧と置き場所の汚れで決まる距離 (IEC 60664-1 の表 F.4) と比べます。電圧は回路図の過渡解析から取ります。家電 (IEC 60335-1) や電源 (IEC 62368-1) など製品の規格が決める距離があれば、そちらに従います");
            });
            ui.add_space(crate::theme::SPACE_S);
            egui::Grid::new("creep_settings").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
                ui.label(i18n::tr("置き場所"));
                let now = c.settings.pollution.clamp(1, 3) as usize - 1;
                let bar = crate::widgets::segment_bar(ui, &[("防湿・乾燥", None), ("屋内", None), ("屋外・結露", None)], Some(now));
                let tips = [
                    "汚れの程度 1: 乾いてきれいな所、または防湿コーティングをかけた基板。いちばん短くてよい",
                    "汚れの程度 2: ふつうの屋内。ほこりはあっても電気を通さず、ときどき結露する",
                    "汚れの程度 3: 室外機・台所・工場。電気を通す汚れ (塩分・油・虫) と結露がある",
                ];
                for (k, b) in bar.iter().enumerate() {
                    if b.clone().on_hover_text(i18n::tr_dyn(tips[k])).clicked() {
                        c.settings.pollution = k as u8 + 1;
                    }
                }
                ui.end_row();
                ui.label(i18n::tr("基板の材料"));
                let name = |m: Material| match m {
                    Material::I => i18n::tr("I (セラミックなど)"),
                    Material::II => i18n::tr("II"),
                    Material::IIIa => i18n::tr("IIIa (ふつうの FR-4)"),
                    Material::IIIb => i18n::tr("IIIb (紙フェノール)"),
                };
                egui::ComboBox::from_id_salt("creep_material").selected_text(name(c.settings.material)).show_ui(ui, |ui| {
                    for m in Material::ALL {
                        ui.selectable_value(&mut c.settings.material, m, name(m));
                    }
                })
                .response
                .on_hover_text(i18n::tr("材料の焦げにくさ (CTI) の組。ふつうのガラスエポキシ (FR-4) は IIIa、安い紙フェノールは IIIb です。データシートや基板屋の仕様に CTI が書いてあります"));
                ui.end_row();
                ui.label("");
                ui.checkbox(&mut c.settings.printed, i18n::tr("表の、基板用の短い距離を使う"))
                    .on_hover_text(i18n::tr("規格の表には、プリント基板の表面用の短い列があります (汚れの程度 1・2 で、材料 IIIb を除く)。製品の規格がそれを認めるときに使います。屋外 (汚れの程度 3) にはありません"));
                ui.end_row();
                ui.label(i18n::tr("見る電圧"));
                ui.add(egui::DragValue::new(&mut c.settings.min_volts).range(0.0..=1000.0).speed(1.0).suffix(i18n::tr(" V を超える組")))
                    .on_hover_text(i18n::tr("これを超える電圧の組だけを見ます。汚れで表面が焦げて短絡する (トラッキング) のは、主にコンセントや母線の電圧です"));
                ui.end_row();
            });
            ui.add_space(crate::theme::SPACE_S);
            if crate::widgets::primary_button_wide(ui, None, "点検する").on_hover_text(i18n::tr("回路図の過渡解析 (まだなら実行します) から、ネットどうしの間のいちばん大きい電圧を取り、表と裏の面で銅の隙間を測ります")).clicked() {
                c.request = true;
            }
            match &c.result {
                None => {}
                Some(Err(e)) => {
                    ui.colored_label(crate::theme::warn(), e);
                }
                Some(Ok(r)) => {
                    let used = c.used;
                    if r.findings.is_empty() {
                        ui.colored_label(crate::theme::ok(), i18n::trf!("✔ {} 組を測り、どれも足りています ({})", r.pairs_checked, used.label()));
                    } else {
                        ui.colored_label(crate::theme::warn(), i18n::trf!("▲ {} 組を測り、{} か所が短い ({})", r.pairs_checked, r.findings.len(), used.label()));
                        egui::ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
                            egui::Grid::new("creep_rows").num_columns(5).striped(true).spacing([10.0, 2.0]).show(ui, |ui| {
                                ui.strong(i18n::tr("ネット"));
                                ui.strong(i18n::tr("電圧"));
                                ui.strong(i18n::tr("今の距離"));
                                ui.strong(i18n::tr("要る距離"));
                                ui.label("");
                                ui.end_row();
                                for f in &r.findings {
                                    let side = if f.both_sides { i18n::tr("表と裏") } else if f.side == Side::Bottom { i18n::tr("裏") } else { i18n::tr("表") };
                                    let part = f.same_part.as_ref().map(|p| i18n::trf!(" ({p} の足どうし)")).unwrap_or_default();
                                    ui.label(format!("{side} {}–{}{part}", f.a, f.b)).on_hover_text(i18n::tr_dyn(&f.message(&used)));
                                    ui.label(format!("{:.0} V", f.volts));
                                    ui.colored_label(crate::theme::warn(), format!("{:.2} mm{}", f.gap_mm, if f.around_slot { "*" } else { "" }));
                                    ui.label(format!("{:.2} mm", f.need_mm));
                                    if ui.small_button(i18n::tr("見る")).on_hover_text(i18n::tr("いちばん狭い所へ移ります")).clicked() {
                                        go = Some(f.at);
                                    }
                                    ui.end_row();
                                }
                            });
                        });
                        if r.findings.iter().any(|f| f.around_slot) {
                            ui.label(egui::RichText::new(i18n::tr("* スリットを回り込んだ道の長さ")).small());
                        }
                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new(i18n::trf!("直し方: 銅を離すか、間に幅 {} mm 以上のスリットを入れます", pcb_core::creepage::groove_mm(used.pollution))).color(crate::learn::NOTE));
                            crate::icons::help(ui, "スリットは基板の切り込みです。防湿コーティングをかけても守れます (置き場所を「防湿・乾燥」として扱えます)。部品の足どうしの距離は部品の形で決まるので、スリットかコーティングで守ります");
                        });
                    }
                    if !r.unknown.is_empty() {
                        ui.label(egui::RichText::new(i18n::trf!("回路図に電圧のないネット (見ていません): {}", r.unknown.join(", "))).small().color(crate::theme::warn()));
                    }
                }
            }
        }));
        if !open {
            self.creep.open = false;
        }
        if let Some(p) = go {
            self.pan = Vec2::new(p.x as f32, p.y as f32);
            self.zoom = self.zoom.max(25.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The window's path on the leak sample board: the schematic's transient run gives the voltages, and the 100 V connector's pins
    /// (0.84 mm apart, 1.4 mm needed indoors) come out, marked among the rule check's findings; coated, nothing does.
    #[test]
    fn the_creepage_of_the_sample_board_finds_the_connector_pins() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples/gate_leak_board.ccproj");
        let p = crate::project::load(&path).unwrap();
        let c = sim_core::from_schematic(&p.schematic).unwrap();
        let tr = sim_core::transient(&c, &sim_core::TranSettings { tstop: 0.1, tstep: 1e-4, uic: false }).unwrap();
        let input = || Ok(pcb_core::creepage::CreepInput::from_signals(tr.signals.iter().map(|s| (s.name.as_str(), s.values.as_slice()))));
        let mut b = BoardEditor { board: p.board.clone(), ..Default::default() };
        b.open_creepage();
        b.creep.request = true;
        assert!(b.take_creep_request() && !b.take_creep_request());
        b.run_creepage(input());
        let r = b.creep.result.as_ref().unwrap().as_ref().unwrap();
        let pins = r.findings.iter().find(|f| f.a == "GND" && f.b == "HV").unwrap();
        assert!(pins.both_sides && pins.same_part.as_deref() == Some("V1") && (pins.gap_mm - 0.84).abs() < 0.01, "{pins:?}");
        assert_eq!(b.violations.iter().filter(|v| v.message.contains(MARK)).count(), r.findings.len());
        // run again coated: the marks of the last run go
        b.creep.settings.pollution = 1;
        b.run_creepage(input());
        assert!(b.creep.result.as_ref().unwrap().as_ref().unwrap().findings.is_empty());
        assert!(!b.violations.iter().any(|v| v.message.contains(MARK)));
        let ctx = egui::Context::default();
        let mut out = ctx.run_ui(Default::default(), |ui| b.creepage_window(ui.ctx()));
        out.textures_delta.clear();
    }
}
