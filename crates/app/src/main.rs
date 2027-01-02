// No console window on Windows (panics are written to %APPDATA%\circuitCad\crash.log instead).
#![windows_subsystem = "windows"]
// Structs with many fields (calculation results, test fixtures) are filled by assigning after `Default::default()`; that reads better than one long initializer.
#![allow(clippy::field_reassign_with_default)]

use board_editor::BoardEditor;
use eframe::egui;
use schematic::SchEditor;

mod args;
mod notes_ui;
mod autosave;
mod board_editor;
mod files;
mod flow_dots;
mod glossary;
mod help;
mod icons;
mod link;
mod bench_guide;
mod ds_reading;
mod bench_tab;
mod bench_io;
mod cat;
mod corners;
mod catalog;
mod ui_svg;
mod report;
mod guide;
mod breadboard;
mod power_on_guide;
mod proto_lessons;
mod measure_guide;
mod multiboard;
mod samples;
mod learn;
mod part_form;
mod logic_plot;
mod plot;
/// Starting width of the left tool panels. The panels only grow to fit their widest line (the analysis tab, a selected part's
/// form, the wire tool's settings), so a narrow start made the circuit shift sideways whenever the tab or the selection changed.
/// The left panels' width, fixed (2026-11-26): a panel that could be resized was pushed wider by its contents (a box of a
/// guessed width grew it every frame). Change it here if a panel needs more.
const PANEL_WIDTH: f32 = 400.0;

/// The width of the left panels: the style sheet's `panel-width` (`assets/ui.css`), else `PANEL_WIDTH`.
pub fn panel_width() -> f32 {
    style::num("panel-width", PANEL_WIDTH).clamp(280.0, 720.0)
}

mod prefs;
mod project;
mod schematic;
mod screenshot;
mod session;
mod settings_window;
mod source_form;
mod startup;
mod style;
mod version_diff;
mod theme;
mod tips;
mod toolbar;
mod canvas_theme;
mod actions;
mod app_actions;
mod widgets;
mod xcheck;
mod xcheck_ac;
mod xcheck_tran;
#[cfg(test)]
mod tests;

use args::apply_args;
use startup::{install_crash_log, install_japanese_font};
use tips::TIPS;


#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Schematic,
    Board,
    /// The prototype on a breadboard (`breadboard/`).
    Proto,
    /// The work on the real board: fitting, first power-on, measuring, pass / fail, repair (`bench_tab.rs`).
    Bench,
}

/// The colour of a screen's tab when chosen, and the faint tint of the tab strip while that screen is open: blue for the
/// schematic, teal for the breadboard, copper for the board, violet for the bench. Dark enough for white text (above 6:1), and
/// apart from the red, amber and green that carry a meaning (`theme`).
fn tab_colors(mode: Mode) -> (egui::Color32, egui::Color32) {
    let fill = match mode {
        Mode::Schematic => egui::Color32::from_rgb(24, 82, 120),
        Mode::Proto => egui::Color32::from_rgb(18, 98, 92),
        Mode::Board => egui::Color32::from_rgb(132, 72, 30),
        Mode::Bench => egui::Color32::from_rgb(92, 62, 132),
    };
    (fill, crate::theme::gray(15).lerp_to_gamma(fill, 0.3))
}

struct App {
    /// "設計の報告書": what goes in, and the document (`report/`).
    report: report::ReportWindow,
    /// "前の版とくらべる" (version_diff.rs).
    versions: version_diff::VersionWindow,
    show_hints: bool,
    mode: Mode,
    sch: SchEditor,
    board_ed: BoardEditor,
    /// The three switches of the requirements' frames and lines as last written to the settings (the file is written when one changes).
    req_view: (bool, bool, bool, bool),
    /// Show what is picked in one of the schematic, the board and the 3D view in the others, and what each had picked last frame.
    link_selection: bool,
    last_focus: (link::Focus, link::Focus),
    /// Multisampling the window was made with, and the setting for the next start (the menu changes only the second).
    smooth_edges_running: bool,
    smooth_edges: bool,
    /// Where the screenshot being taken goes (the capture arrives a frame after the request).
    shot_path: Option<std::path::PathBuf>,
    help: help::Help,
    /// Finished lessons (saved in the app data folder) and the learning-path window.
    progress: learn::Progress,
    learn: learn::LearnWindow,
    glossary: glossary::GlossaryWindow,
    /// The practice at reading a resistor's colour bands (「学ぶ」).
    color_practice: learn::ColorPractice,
    /// The screen catalog for development (`--catalog`, catalog.rs).
    catalog: catalog::Catalog,
    /// Where to write the window as an SVG at the end of this frame (the catalog's button, or `--ui-svg` with the screenshot; ui_svg.rs).
    ui_svg_now: Option<std::path::PathBuf>,
    /// AccessKit was turned on for the SVG: the widgets' tree is there in this frame (ui_svg.rs nests the shapes by it).
    ui_svg_tree: bool,
    /// `--ui-svg FILE`: the SVG written with the automatic screenshot.
    ui_svg_at_shot: Option<std::path::PathBuf>,
    /// The guide window of the bench step ("組み立てて、性能を測る").
    measure: measure_guide::MeasureGuide,
    bench: bench_guide::BenchGuide,
    /// The running prototype lesson (`proto_lessons.rs`), if any.
    proto: Option<proto_lessons::ActiveProto>,
    power_on: power_on_guide::PowerOnGuide,
    /// The bench tab ("実機"): its steps and the parts ticked as fitted.
    bench_tab: bench_tab::BenchTab,
    /// The real serial monitor and the meter (`bench_io.rs`).
    bench_io: bench_io::BenchIo,
    /// "何を作る?" (`guide.rs`) and the cat at the bottom right (`cat.rs`).
    guide: guide::GuideWindow,
    cat: cat::Cat,
    /// The prototype tab ("試作"): the breadboard view.
    breadboard: breadboard::BreadboardView,
    /// `--screenshot <file>`: (file, frames left before the capture); the app closes after saving.
    auto_shot: Option<(std::path::PathBuf, u32)>,
    /// The `.ccproj` file the schematic and board were opened from / last saved to.
    project: Option<std::path::PathBuf>,
    /// The boards of the project (one unless several were added) and the links between them (`multiboard.rs`); whether the boards parked
    /// aside have changes not saved; the window of the boards and links.
    system: project::System,
    system_dirty: bool,
    /// The sheet's and the board's `doc` when the project was opened or saved (`follow_project`).
    project_docs: (u64, u64),
    boards: multiboard::BoardsWindow,
    /// The undo and redo steps of the boards parked aside, by board name (they come back when the board is opened again).
    histories: std::collections::HashMap<String, multiboard::Histories>,
    /// Set once the user agreed to close (or a script closes the window), so the unsaved-changes question is not asked again.
    closing_ok: bool,
    /// The files and the tab are written to `session.json` at the close (`session.rs`): a launch for a screenshot or the catalog leaves it off.
    keep_session: bool,
    /// 「見た目の調査」(F12): what the style sheet gives the widget clicked (style/inspect.rs).
    inspector: style::inspect::Inspector,
    /// The window's title as last sent (the file's name and the unsaved mark: window_title), sent again only when it changes.
    window_title: String,
    /// The first-launch welcome card is up (only when started with no arguments and no lesson finished yet).
    welcome: bool,
    /// A copy of unsaved work left by an earlier run (asked about at start-up), and when the copy was last written.
    recovery: Option<autosave::Found>,
    last_autosave: std::time::Instant,
    /// When unsaved work was last copied by the autosave (shown on the status line).
    autosaved_at: Option<std::time::Instant>,
    /// The command palette (Ctrl+K) and what was chosen in it lately.
    palette: actions::Palette,
    palette_recent: Vec<String>,
    /// The settings as last applied (`settings_window.rs`); the editors keep their own copies of what they use.
    prefs: prefs::Prefs,
    settings_open: bool,
    settings_tab: settings_window::SettingsTab,
}

impl App {
    /// The part or net picked in the schematic or on the board (the one that changed) goes to the other as `linked`; the 3D view reads
    /// the board's. With the link off, nothing is shown in the other.
    fn sync_focus(&mut self) {
        if !self.link_selection {
            if !self.sch.linked.is_empty() || !self.board_ed.linked.is_empty() {
                self.sch.linked = Default::default();
                self.board_ed.linked = Default::default();
            }
            return;
        }
        let (s, b) = (self.sch.focus(), self.board_ed.focus());
        if s != self.last_focus.0 {
            // a pick on the sheet; putting it away puts away what the board shows of it
            self.board_ed.linked = s.clone();
            self.sch.linked = Default::default();
            self.last_focus.0 = s;
        } else if b != self.last_focus.1 {
            self.sch.linked = b.clone();
            self.board_ed.linked = Default::default();
            self.last_focus.1 = b;
            // a part on another sheet (a copy of a child sheet): the schematic opens it; opening it puts the sheet's own pick away,
            // which is not a new pick
            if self.sch.reveal_linked() {
                self.last_focus.0 = self.sch.focus();
            }
        }
    }

    /// The schematic's self-heating temperatures go to the board's 3D view while it paints the parts by temperature; its button to work them
    /// out runs the schematic's calculation here.
    fn sync_heat(&mut self) {
        if self.board_ed.take_heat_request() {
            self.sch.heat.view = Some(self.sch.run_self_heat());
            if let Some(Err(e)) = &self.sch.heat.view {
                self.board_ed.status = format!("自己発熱の計算に失敗: {e} (回路図の電源やつながりを確かめてください)");
            }
        }
        if self.board_ed.take_thermal_request() {
            self.sch.heat.view = Some(self.sch.run_self_heat());
            let sources = match &self.sch.heat.view {
                Some(Ok(v)) => {
                    self.board_ed.thermal.traces = v.traces.clone();
                    Ok(self.sch.thermal_sources(v))
                }
                Some(Err(e)) => Err(format!("自己発熱の計算に失敗: {e} (回路図の電源やつながりを確かめてください)")),
                None => Err("自己発熱を計算できませんでした".into()),
            };
            self.board_ed.run_thermal_map(sources);
        }
        if std::mem::take(&mut self.sch.leak.to_board) {
            self.mode = Mode::Board;
            self.board_ed.open_leak_map();
        }
        if self.board_ed.take_noise_request() {
            let input = self.sch.noise_inputs();
            self.board_ed.run_noise_map(input);
        }
        if self.board_ed.take_creep_request() {
            let input = self.sch.creep_input();
            self.board_ed.run_creepage(input);
        }
        if self.board_ed.take_leak_request() {
            let input = if self.board_ed.noise.leak_custom { self.sch.creep_input().and_then(|w| self.board_ed.custom_leak_input(&w)) } else { self.sch.leak_board_input() };
            self.board_ed.run_leak_map(input);
        }
        if self.board_ed.take_thermal_tran_request() {
            let sources = self.sch.thermal_profiles(self.board_ed.thermal_sources());
            self.board_ed.run_thermal_transient(Some(sources));
        }
        if let Some(k) = self.board_ed.take_apart_request() {
            self.board_ed.status = format!("回路図の「設計の要件」に「{}」({} と {} を {} mm 離す) を足しました", k.name, k.a.join(","), k.b.join(","), k.min_dist);
            self.sch.sch.requirements.apart.push(k);
            self.sch.req.dirty = true;
        }
        // "3D で見る" under the temperature over time: the board's 3D view with the heat colours
        if std::mem::take(&mut self.sch.heat.show_3d) {
            self.mode = Mode::Board;
            self.board_ed.open_view3d();
            self.board_ed.view3d_heat(true);
        }
        if !self.board_ed.view3d_wants_heat() {
            return;
        }
        use schematic::selfheat_tran::TranPaint;
        let paint = self.sch.heat.paint;
        let temps = match (&self.sch.heat.tran, &self.sch.heat.view) {
            (Some(Ok(v)), _) if paint != TranPaint::Steady => {
                let at = if let TranPaint::At(t) = paint { Some(t) } else { None };
                Some(board_editor::PartTemps { ambient: v.ambient, parts: v.temps(at), source: schematic::selfheat_tran::HeatTranView::paint_source(paint), ..Default::default() })
            }
            (_, Some(Ok(v))) => Some(board_editor::PartTemps { ambient: v.ambient, parts: v.parts.iter().map(|p| (p.name.clone(), p.temp_c, p.power)).collect(), ..Default::default() }),
            _ => None,
        };
        self.board_ed.set_part_temps(temps);
    }

    /// Does what a button of the bench tab asked for.
    fn bench_action(&mut self, a: bench_tab::BenchAction) {
        use bench_tab::BenchAction as B;
        match a {
            B::ToBoard => self.mode = Mode::Board,
            B::ToSchematic(key) => {
                self.mode = Mode::Schematic;
                if !key.is_empty() {
                    self.sch.open_analysis_section(key);
                }
            }
            B::Lesson(i) => {
                self.mode = Mode::Schematic;
                self.sch.start_lesson(i);
            }
            B::BoardRepairLesson => self.start_board_lesson(7),
            B::Guide(id) => self.bench.show_guide(id),
            B::MeasureGuide => self.measure.open = true,
            B::Monitor => self.bench_io.show(None),
            B::MeterSetup => self.bench_io.meter_open = true,
            B::ReadMeter(net) => {
                self.bench_io.start_read(bench_io::ReadFor::Net(net.clone()));
                self.sch.status = i18n::trf!("{} を計器から読んでいます…", net);
            }
            B::SaveSheet => {
                if let Some(msg) = self.bench_tab.save_sheet(&self.board_ed.board) {
                    self.sch.status = msg;
                }
            }
            B::SavePrintCheck => {
                self.board_ed.export_print_check(pcb_core::Side::Top);
                self.sch.status = self.board_ed.status.clone();
            }
        }
    }

    /// The meter's readings that are settled go where they were asked for: a row's "実測", the setup's "試しに読む", the log; a
    /// log asked to start is named here (the sheet knows its logs). Every frame.
    fn take_meter_readings(&mut self) {
        if std::mem::take(&mut self.bench_io.log_start_asked) {
            let name = self.sch.free_log_name(&i18n::tr("計器の記録"));
            self.sch.status = i18n::trf!("計器を {} 秒ごとに読んで「{}」に記録します (時間の記録の窓)", self.bench_io.log_every, name);
            self.bench_io.start_logging(name);
        }
        for (what, r) in self.bench_io.take_done() {
            match (what, r) {
                (bench_io::ReadFor::Net(net), Ok((v, sd))) => {
                    self.sch.set_dc_reading(&net, Some((v, sd.unwrap_or(0.0))));
                    self.bench_tab.forget_typed(&net);
                    self.sch.status = i18n::trf!("{} を計器から読みました: {}V", net, bench_io::reading_text(v, sd));
                }
                (bench_io::ReadFor::Try, r) => self.bench_io.last = Some(r),
                (bench_io::ReadFor::Log, Ok((v, sd))) => {
                    if let Some(lg) = &self.bench_io.logging {
                        let with_sd = !self.bench_io.meter_sd.trim().is_empty();
                        self.sch.log_meter_reading(&lg.name, v, sd, with_sd);
                    }
                }
                (what, Err(e)) => {
                    // a log keeps going past a reading that failed (counted in the meter's window)
                    if what != bench_io::ReadFor::Log {
                        self.sch.status = i18n::trf!("計器から読めませんでした: {}", e);
                        self.bench_io.meter_open = true;
                    }
                    self.bench_io.last = Some(Err(e));
                }
            }
        }
    }

    /// Carry the board's copper resistance to the schematic's simulations, or take it away.
    fn apply_post_layout(&mut self, on: bool) {
        if !on {
            self.sch.wiring.clear();
            self.sch.couplings.clear();
            self.sch.heat_copper.clear();
            self.sch.board_heat = None;
            self.board_ed.post_layout_fresh = false;
            self.board_ed.post_layout_on = None;
            self.board_ed.status = "配線の抵抗・インダクタンス・容量を外しました。回路図のシミュレーションは理想の配線に戻ります".into();
            return;
        }
        let spec = pcb_core::irdrop::IrSpec::default();
        let series = pcb_core::irdrop::wiring_resistances(&self.board_ed.board, &spec);
        self.sch.couplings = pcb_core::irdrop::wiring_couplings(&series, &spec).into_iter().map(|c| sim_core::WiringK { a: c.a, b: c.b, k: c.k }).collect();
        self.sch.heat_copper = pcb_core::heat_copper::conductances(&self.board_ed.board, spec.thickness_um);
        // the heat runs put the parts that give off heat on the board's temperature grid
        self.sch.board_heat = Some(schematic::BoardHeat::new(self.board_ed.board.clone(), series.clone()));
        self.sch.wiring = series.into_iter().map(|w| sim_core::WiringR { refdes: w.refdes, pin: w.pin, ohm: w.ohm, henry: w.henry, farad: w.farad }).collect();
        self.board_ed.post_layout_fresh = !self.sch.wiring.is_empty();
        self.board_ed.post_layout_on = (!self.sch.wiring.is_empty()).then(|| board_editor::copper_fingerprint(&self.board_ed.board));
        self.board_ed.status = if self.sch.wiring.is_empty() {
            "配線されたネットがないので、反映するものがありません。先に配線してください".into()
        } else {
            format!("{} ピンの配線の抵抗を回路図のシミュレーションに反映しました。回路図に戻って解析を実行してください", self.sch.wiring.len())
        };
    }
}

impl Default for App {
    fn default() -> Self {
        Self { color_practice: Default::default(), welcome: false, show_hints: true, mode: Mode::Schematic, sch: SchEditor::default(), board_ed: BoardEditor::default(), req_view: (true, true, true, true), link_selection: true, last_focus: Default::default(), smooth_edges_running: true, smooth_edges: true, shot_path: None, help: help::Help::default(), progress: learn::Progress::default(), learn: learn::LearnWindow::default(), glossary: glossary::GlossaryWindow::default(), catalog: Default::default(), ui_svg_now: None, ui_svg_tree: false, ui_svg_at_shot: None, measure: measure_guide::MeasureGuide::default(), bench: bench_guide::BenchGuide::default(), proto: None, power_on: Default::default(), bench_tab: Default::default(), bench_io: Default::default(), guide: Default::default(), cat: Default::default(), breadboard: Default::default(), auto_shot: None, project: None, system: project::System::default(), system_dirty: false, project_docs: (0, 0), boards: multiboard::BoardsWindow::default(), histories: Default::default(), closing_ok: false, keep_session: false, inspector: Default::default(), window_title: String::new(), recovery: None, last_autosave: std::time::Instant::now(), autosaved_at: None, palette: Default::default(), palette_recent: vec![], prefs: prefs::Prefs::default(), settings_open: false, settings_tab: Default::default(), report: Default::default(), versions: Default::default() }
    }
}

impl App {
    /// A fresh app with the saved settings and learning record, as a launch makes it (before the command line is applied).
    fn launched(ctx: &egui::Context, smooth_edges: bool) -> App {
        let mut app = App::default();
        app.progress = learn::Progress::load(&learn::Progress::default_file());
        app.bench_io = bench_io::BenchIo::load(bench_io::BenchIo::default_file());
        let prefs = prefs::Prefs::load(&prefs::Prefs::default_file());
        app.apply_prefs(ctx, &prefs);
        app.smooth_edges_running = smooth_edges;
        app.board_ed.grid = prefs.board_grid;
        (app.sch.req.frames, app.board_ed.show_req_marks, app.board_ed.show_req_lines, app.board_ed.show_sheets) = (prefs.req_frames, prefs.req_groups, prefs.req_lines, prefs.sheet_colors);
        app.req_view = (prefs.req_frames, prefs.req_groups, prefs.req_lines, prefs.sheet_colors);
        app
    }

    /// The screen catalog's window; a picked screen replaces the whole app with a fresh one opened with that screen's options.
    fn catalog_window(&mut self, ctx: &egui::Context) {
        let picked = self.catalog.show(ctx);
        if let Some(path) = self.catalog.svg_request.take() {
            self.ui_svg_now = Some(path);
        }
        let Some(args) = picked else { return };
        let catalog = std::mem::take(&mut self.catalog);
        let mut app = App::launched(ctx, self.smooth_edges_running);
        apply_args(&mut app, &args);
        startup::apply_panel_theme(ctx);
        app.catalog = catalog;
        // a screenshot asked for on the command line (`--catalog NAME --screenshot F`) is of the screen opened
        app.auto_shot = self.auto_shot.take();
        app.ui_svg_at_shot = self.ui_svg_at_shot.take();
        *self = app;
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        self.frame(ui, frame);
        // the widgets drawn this frame, for the inspector's pick (their kinds and texts are known only at the end of a frame)
        self.inspector.end_frame(ui.ctx());
        // the window as shapes for Figma, once everything of this frame is painted. AccessKit's tree of the widgets (their nesting)
        // is made only while it is on, from the start of a frame: on for one frame, the SVG written at its end, then off again
        if self.ui_svg_now.is_some() && !self.ui_svg_tree {
            ui.ctx().enable_accesskit();
            self.ui_svg_tree = true;
            ui.ctx().request_repaint();
            return;
        }
        if let Some(path) = self.ui_svg_now.take() {
            self.ui_svg_tree = false;
            ui.ctx().disable_accesskit();
            let msg = match std::fs::write(&path, ui_svg::capture(ui.ctx())) {
                Ok(()) => format!("画面を SVG に書き出しました: {}", path.display()),
                Err(e) => format!("SVG を書けません ({}): {e}", path.display()),
            };
            println!("{msg}");
            self.sch.status = msg;
        }
    }
}

impl App {
    fn frame(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        // the panel text sizes, off the sizes at which the font drops the minus on this screen (UI scale, monitor DPI)
        theme::keep_minus_signs(ui.ctx());
        // the style sheet saved in an editor (style/mod.rs), and the inspector of it (F12)
        if let Some(m) = style::tick(ui.ctx()) {
            self.sch.status = m;
        }
        if let Some(m) = self.inspector.frame(ui.ctx()) {
            self.sch.status = m;
        }
        // results computed on other threads (the transient analysis, the fault scan), whatever tab is shown
        self.sch.poll_jobs(ui.ctx());
        // the circuit a part was tried in: opened once the person has said what to do with unsaved changes
        if let Some(t) = self.sch.try_open.take()
            && self.confirm_unsaved_one(true, "開くと、いまの回路図は置き換わります。")
        {
            self.sch.open_try(t);
            self.mode = Mode::Schematic;
        }
        // closing the window with unsaved changes: ask first
        if ui.ctx().input(|i| i.viewport().close_requested()) && !self.closing_ok && self.dirty() {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::CancelClose);
            if self.confirm_unsaved("このまま閉じると、変更は失われます。") {
                self.closing_ok = true;
                ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
        // the copy of unsaved work goes away once the window really closes with nothing to lose
        if ui.ctx().input(|i| i.viewport().close_requested()) && (self.closing_ok || !self.dirty()) {
            autosave::clear(&autosave::default_dir());
            self.remember_session();
            self.sch.put_form_away();
        }
        self.follow_project();
        self.update_window_title(ui.ctx());
        self.tick_autosave(ui.ctx());
        self.recovery_window(ui.ctx());
        // the switches of the requirements' frames and of the sheet colours survive a restart
        let now = (self.sch.req.frames, self.board_ed.show_req_marks, self.board_ed.show_req_lines, self.board_ed.show_sheets);
        if now != self.req_view {
            self.req_view = now;
            let file = prefs::Prefs::default_file();
            if let Err(e) = (prefs::Prefs { req_frames: now.0, req_groups: now.1, req_lines: now.2, sheet_colors: now.3, ..prefs::Prefs::load(&file) }).save(&file) {
                self.sch.status = e;
            }
        }
        self.sync_focus();
        self.sync_heat();
        self.finish_screenshot(ui);
        self.tick_auto_screenshot(ui);
        self.global_keys(ui.ctx());
        self.palette_ui(ui.ctx());
        self.save_analysis_pins();
        self.save_flow_dots();
        // F1, and the small "操作" buttons of the panels, open the guide
        if ui.input(|i| i.key_pressed(egui::Key::F1)) {
            self.help.show(if self.mode == Mode::Schematic { help::HelpTab::Schematic } else { help::HelpTab::Board });
        }
        match self.board_ed.currents_request.take() {
            Some(board_editor::CurrentSource::Dc) => {
                let currents = self.sch.dc_net_currents();
                // taken for "全部つなぐ": the route follows at once and the panel stays shut (opening it switches the tool to the
                // wire tool and pushes the step list below the fold, with "DRC を実行" out of sight)
                let for_route = self.board_ed.route_after_currents.is_some();
                self.board_ed.use_simulated_currents(currents, vec![]);
                if for_route {
                    self.board_ed.close_width_panel();
                }
            }
            Some(board_editor::CurrentSource::Tran) => match self.sch.tran_net_currents() {
                Ok((currents, stats)) => self.board_ed.use_simulated_currents(Ok(currents), stats),
                Err(e) => self.board_ed.use_simulated_currents(Err(e), vec![]),
            },
            None => {}
        }
        // the window of a net asked for the DC current of that net alone
        if let Some(net) = self.board_ed.net_current_request.take() {
            let currents = self.sch.dc_net_currents();
            self.board_ed.fill_net_current(&net, currents);
        }
        // "全部" was pressed with no currents declared: the currents are in now (or could not be had), so route
        if let Some(net) = self.board_ed.route_after_currents.take() {
            self.board_ed.autoroute_now(net.as_deref());
        }
        if std::mem::take(&mut self.board_ed.renumber_request) {
            let plan = self.board_ed.renumber_plan();
            let answer = self.sch.sch.rename_parts(&plan);
            self.board_ed.renumber_applied(&plan, answer);
        }
        if std::mem::take(&mut self.board_ed.lead_parts_request) {
            let changed = self.sch.sch.to_lead_parts();
            self.board_ed.import_from_schematic(&self.sch);
            self.board_ed.status = format!("{} 個をリード部品の形にして、取り込み直しました ({})。パッドが大きくなったので、DRC と配線を確かめてください", changed.len(), changed.join("・"));
        }
        if std::mem::take(&mut self.board_ed.to_schematic_request) {
            let trades = self.board_ed.board.pin_map.clone();
            let answer = self.sch.sch.apply_pin_trades(&trades);
            self.board_ed.trades_applied(answer);
        }
        // a board of the project that gets its ground from a linked board: the ERC does not ask for a ground symbol (L7)
        if self.system.is_multi() || self.sch.ground_from.is_some() {
            self.sch.ground_from = self.system.ground_from(&self.sch.sch);
        }
        // a finding accepted (or taken back) in the board's list goes into the schematic's table too
        if let Some((add, w)) = self.board_ed.waiver_request.take() {
            let list = &mut self.sch.sch.requirements.waivers;
            let same = |x: &design_spec::Waiver| x.kind == w.kind && x.name == w.name && (x.item.is_empty() || x.item == w.item);
            if add {
                if !list.iter().any(&same) {
                    list.push(w);
                }
            } else {
                list.retain(|x| !same(x));
            }
        }
        if std::mem::take(&mut self.board_ed.open_sch_requirements) {
            self.mode = Mode::Schematic;
            self.sch.open_requirements();
        }
        if let Some(on) = self.board_ed.post_layout_request.take().or_else(|| self.sch.post_layout_request.take()) {
            self.apply_post_layout(on);
        }
        if let Some(t) = self.sch.help_request.take().or_else(|| self.board_ed.help_request.take()) {
            self.help.show(t);
        }
        self.help.window(ui.ctx());
        // finished lessons go into the saved record; the learning-path window can start one
        if let Some(id) = self.sch.finished_lesson() {
            self.progress.mark(id);
        }
        if let Some(id) = self.board_ed.finished_board_lesson() {
            self.progress.mark(id);
        }
        if let Some(key) = self.sch.finished_challenge() {
            self.progress.mark(&key);
        }
        let mut action = self.learn.show(ui.ctx(), &mut self.progress);
        if let Some(word) = self.sch.glossary_request.take().or_else(|| self.board_ed.glossary_request.take()) {
            self.glossary.open_at(word);
        }
        self.catalog_window(ui.ctx());
        self.color_practice.show(ui.ctx());
        match self.glossary.show(ui.ctx()) {
            Some(glossary::Target::Schematic(i)) => {
                self.mode = Mode::Schematic;
                self.sch.start_lesson(i);
            }
            Some(glossary::Target::Board(which)) => self.start_board_lesson(which),
            None => {}
        }
        let welcome_choice = if self.welcome { learn::welcome_card(ui.ctx(), &self.progress) } else { None };
        if let Some(choice) = welcome_choice {
            self.welcome = false;
            self.progress.mark_welcomed();
            match choice {
                learn::Welcome::Start(a) => action = Some(a),
                learn::Welcome::Path => {
                    self.learn.select(learn::FIRST_PATH_ID);
                    self.learn.open = true;
                }
                learn::Welcome::Guide => self.help.show(help::HelpTab::Schematic),
                learn::Welcome::Close => {}
            }
        }
        if let Some(action) = action {
            match action {
                learn::Action::Lesson(id) => {
                    if let Some(i) = schematic::lesson_ids().iter().position(|l| *l == id) {
                        self.mode = Mode::Schematic;
                        self.sch.start_lesson(i);
                    }
                }
                learn::Action::Build(id) => {
                    self.mode = Mode::Schematic;
                    self.sch.start_challenge(id, 0);
                }
                learn::Action::Board(n) => self.start_board_lesson(n),
                learn::Action::Measure => self.measure.open = true,
                learn::Action::Hands(id) => self.bench.show_guide(id),
                learn::Action::Proto(id) => {
                    if let Some(i) = proto_lessons::find(id) {
                        self.start_proto_lesson(i);
                    }
                }
            }
        }
        self.proto_lesson_frame(ui.ctx());
        // the hands-on checklists: every box ticked records the item
        self.boards_window(ui.ctx());
        if let Some(id) = self.bench.show(ui.ctx(), &mut self.progress) {
            self.progress.mark(id);
        }
        if std::mem::take(&mut self.bench.want_power_on) {
            self.power_on.open_for(&self.sch);
        }
        // the bench tab draws the guide in its step: not as a window as well
        if !(self.mode == Mode::Bench && self.bench_tab.step == bench_tab::Step::PowerOn) {
            self.power_on.show(ui.ctx(), &self.sch);
        }
        // the bench step: the guide window, and "three readings compared with the simulation" finishes it
        let compared = self.sch.compared_measurements();
        if compared >= 3 {
            self.progress.mark("build_psu");
        }
        if let Some(learn_action) = self.measure.show(ui.ctx(), &mut self.progress, compared, self.sch.spec_rows()) {
            match learn_action {
                measure_guide::GuideAction::AddRows => {
                    self.mode = Mode::Schematic;
                    self.sch.add_measure_rows();
                }
            }
        }
        egui::Panel::top("menu").show(ui, |ui| {
            style::dom::scope(ui, "panel#menu", |ui| {
            egui::MenuBar::new().ui(ui, |ui| {
                // a small dot = not saved; ⚠ (orange) = the board does not match the schematic
                let unsaved = |dirty: bool| if dirty { " •" } else { "" };
                // the four tabs as one switch in a sunken strip, apart from the menus (one of them is always chosen); each screen has
                // its own colour, on the chosen tab and as a faint tint of the strip, so a glance tells which screen is open. The app's
                // own button padding inside it, as the menu line draws its items tight
                let (fill, tint) = tab_colors(self.mode);
                egui::Frame::new().fill(tint).stroke(egui::Stroke::new(1.0, crate::theme::gray(48))).corner_radius(6).inner_margin(2).show(ui, |ui| {
                    ui.set_style(ui.ctx().style_of(ui.ctx().theme()));
                    ui.spacing_mut().item_spacing.x = 2.0;
                    ui.visuals_mut().selection.bg_fill = fill;
                    let sch_tab = format!("{}{}", i18n::tr("回路図"), unsaved(self.sch.dirty()));
                    ui.selectable_value(&mut self.mode, Mode::Schematic, sch_tab)
                        .on_hover_text(if self.sch.dirty() { i18n::tr("回路図の画面。• は保存していない変更があるしるしです") } else { i18n::tr("回路図の画面。部品を置いて配線し、シミュレーションします") });
                    ui.selectable_value(&mut self.mode, Mode::Proto, i18n::tr("試作"))
                        .on_hover_text(i18n::tr("ブレッドボードで組む画面。回路図の部品を、どの穴に差すかを並べます。つながっている穴が光り、差し替えもできます。回路図と違うつなぎ方は知らせます"));
                    let stale = !self.board_ed.schematic_diff(&self.sch).is_empty();
                    let board_tab = format!("{}{}{}", i18n::tr("基板"), unsaved(self.board_ed.dirty()), if stale { " ⚠" } else { "" });
                    let board_tab = if stale && self.mode != Mode::Board { egui::RichText::new(board_tab).color(crate::theme::warn()) } else { egui::RichText::new(board_tab) };
                    ui.selectable_value(&mut self.mode, Mode::Board, board_tab)
                        .on_hover_text(if stale { i18n::tr("⚠ 回路図と基板が合っていません。基板の画面で「回路図から取り込み」を押すと反映されます (詳しくは基板の左パネル)") } else { i18n::tr("基板の画面。回路図から部品を取り込んで、配置・配線します。• は保存していない変更があるしるしです") });
                    ui.selectable_value(&mut self.mode, Mode::Bench, i18n::tr("実機"))
                        .on_hover_text(i18n::tr("届いた基板を組み立てて動かす画面。組み立て → 電源投入 → 測る → 合否 → 修理 の手順が左に、基板の配置図が真ん中に出て、手順ごとに付ける部品や測る点が光ります"));
                });
                // a project of several boards: which one is in the editors
                if self.system.names.len() > 1 {
                    let mut k = self.system.active;
                    egui::ComboBox::from_id_salt("board_of_system").selected_text(format!("{} {}", i18n::tr("基板:"), self.system.names[k])).show_ui(ui, |ui| {
                        for (i, n) in self.system.names.iter().enumerate() {
                            ui.selectable_value(&mut k, i, n);
                        }
                    }).response.on_hover_text(i18n::tr("このプロジェクトの基板 (回路図と基板の組) を切り替えます。つなぎは「ファイル → 基板どうしのつなぎ…」"));
                    if k != self.system.active {
                        self.switch_board(k);
                    }
                }
                ui.separator();
                // the bench tab's own data (the spec table's readings) is the schematic's
                let sch_mode = self.mode != Mode::Board;
                ui.menu_button(i18n::tr("ファイル"), |ui| {
                    // one rule for 新規 / 開く / 保存 (also Ctrl+N / O / S and the toolbar): a project is saved whole, else the tab's file
                    let target = self.save_target();
                    let project = self.is_project();
                    ui.label(egui::RichText::new(i18n::trf!("保存先: {target}")).weak().small())
                        .on_hover_text(i18n::tr("「保存」が書くファイルです。プロジェクト (.ccproj) を開いているときは、どのタブからでも回路図と基板をまとめて保存します。プロジェクトでないときは、いま見ているタブの回路図 (.schjson) か基板 (.pcbjson) を保存します"));
                    let new_tip = if project { i18n::tr("回路図と基板を空にして、新しく始めます (いまのプロジェクトから離れます。ファイルは消えません)") } else if sch_mode { i18n::tr("いまの回路図を空にして、新しく始めます (基板はそのまま)") } else { i18n::tr("いまの基板を空にして、新しく始めます (回路図はそのまま)") };
                    if ui.add(egui::Button::new(i18n::tr("新規")).shortcut_text(crate::actions::action(crate::actions::Act::New).key)).on_hover_text(new_tip).clicked() {
                        ui.close();
                        self.new_current();
                    }
                    if ui.add(egui::Button::new(i18n::tr("開く…")).shortcut_text(crate::actions::action(crate::actions::Act::Open).key)).on_hover_text(i18n::tr("保存したファイルを開きます: プロジェクト (.ccproj、回路図と基板をまとめたもの)・回路図 (.schjson)・基板 (.pcbjson)")).clicked() {
                        ui.close();
                        self.open_any();
                    }
                    if ui.button(i18n::tr("KiCad の回路図を開く…")).on_hover_text(i18n::tr("KiCad 6 以降の回路図 (.kicad_sch) を取り込みます。部品はこのソフトの記号で並べ直し、つながりはネットの名前で表します (KiCad の図の形・位置は引き継ぎません)。子シート・バスなど読めないものは、取り込んだあとの案内に出ます")).clicked() && self.confirm_unsaved_one(true, "開くと、いまの回路図は置き換わります。") {
                        self.sch.open_kicad_sch();
                        self.mode = Mode::Schematic;
                        ui.close();
                    }
                    if ui.button(i18n::tr("LTspice の回路図を開く…")).on_hover_text(i18n::tr("LTspice の回路図 (.asc) を取り込みます。部品はこのソフトの記号で並べ直し、つながりはネットの名前で表します。抵抗・コンデンサ・コイル・電圧源と、ライブラリにある型番のダイオード・トランジスタ・IC はシミュレーションできます。.tran と .ac は解析の欄に入ります。読めなかったものは、取り込んだあとの案内に出ます")).clicked() && self.confirm_unsaved_one(true, "開くと、いまの回路図は置き換わります。") {
                        self.sch.open_ltspice();
                        self.mode = Mode::Schematic;
                        ui.close();
                    }
                    ui.menu_button(i18n::tr("サンプル回路を開く"), |ui| {
                        for s in samples::SAMPLES {
                            if ui.button(i18n::tr(s.title)).on_hover_text(i18n::tr(s.about)).clicked() {
                                if self.confirm_unsaved_one(true, "開くと、いまの回路図は置き換わります。") && self.sch.open_sample(s.title, s.json) {
                                    self.mode = Mode::Schematic;
                                    if s.live {
                                        self.sch.start_live_logic();
                                    }
                                }
                                ui.close();
                            }
                        }
                        ui.separator();
                        if ui.button(i18n::tr("複数の基板のサンプル (メイン基板とセンサー基板を I2C でつなぐ)")).on_hover_text(i18n::tr("2 枚の基板 (回路図と基板の組) を 1 つのプロジェクトに入れ、両方のコネクタ J1 をつないだ例です。「基板どうしのつなぎ」の窓で、ピンごとの信号の照合と、全体の部品表 (センサー基板は 3 枚作る) を見られます")).clicked() {
                            if self.confirm_unsaved("開くと、いまの回路図と基板は置き換わります。") {
                                self.open_multiboard_sample();
                            }
                            ui.close();
                        }
                        if ui.button(i18n::tr("ケーブルでつなぐサンプル (同じ 2 枚をケーブルで)")).on_hover_text(i18n::tr("上と同じ 2 枚の基板を横に並べ、4 本の線のケーブルでつないだ例です。「基板どうしのつなぎ」の窓で、線の表 (色・両端のピン・相手のハウジング) と、ケーブルの図 (SVG) と線の表 (CSV) の保存を試せます")).clicked() {
                            if self.confirm_unsaved("開くと、いまの回路図と基板は置き換わります。") {
                                self.open_cable_sample();
                            }
                            ui.close();
                        }
                    }).response.on_hover_text(i18n::tr("できあがった回路をすぐ開いて、動かしてみます。保存するときは別の名前になるので、サンプルは壊れません"));
                    ui.separator();
                    if ui.add(egui::Button::new(i18n::tr("保存")).shortcut_text(crate::actions::action(crate::actions::Act::Save).key)).on_hover_text(i18n::trf!("{target} に上書き保存します。まだ保存していなければ、保存先を選びます")).clicked() {
                        ui.close();
                        self.save_current(false);
                    }
                    if ui.add(egui::Button::new(i18n::tr("名前を付けて保存…")).shortcut_text(crate::actions::action(crate::actions::Act::SaveAs).key)).on_hover_text(i18n::trf!("{target} を、別の名前で保存します")).clicked() {
                        ui.close();
                        self.save_current(true);
                    }
                    if !project && ui.button(i18n::tr("回路図と基板をプロジェクトにまとめて保存…")).on_hover_text(i18n::tr("回路図と基板を 1 つのファイル (.ccproj) にまとめて保存します。そのあとは、どのタブの「保存」(Ctrl+S) でも、まとめて保存されます")).clicked() {
                        ui.close();
                        self.save_project(true);
                    }
                    if ui.button(i18n::tr("基板どうしのつなぎ… (複数の基板)")).on_hover_text(i18n::tr("ひとつのプロジェクトに基板を足して、コネクタどうしのつなぎを登録し、ピンごとに信号が合っているかを調べます。全体の部品表も出せます")).clicked() {
                        self.boards.open = true;
                        ui.close();
                    }
                    ui.separator();
                    if ui.button(i18n::tr("画面をPNGで保存…")).on_hover_text(i18n::tr("いま見えている画面 (回路図・電圧の色・波形・基板) を画像にします。レポートや質問への添付に使えます")).clicked() {
                        if let Some(p) = rfd::FileDialog::new().add_filter("PNG画像", &["png"]).set_file_name("circuitCad.png").save_file() {
                            self.shot_path = Some(p);
                            // the dialog is closed by the time the next frame is drawn, so the capture shows the app only
                            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::default()));
                        }
                        ui.close();
                    }
                    if ui.button(i18n::tr("前の版とくらべる…")).on_hover_text(i18n::tr("保存してある版・git のコミット・別のファイルと、いまの回路図と基板を見くらべます。変わった所を一覧にして、図と基板に色で重ねます")).clicked() {
                        self.open_versions();
                        ui.close();
                    }
                    if ui.button(i18n::tr("設計の報告書…")).on_hover_text(i18n::tr("回路図・回した解析の波形と合否・部品表・基板の絵と点検を、1 つの HTML にまとめます。記録、提出、人に見せるときに。ブラウザの印刷で PDF にもできます")).clicked() {
                        self.open_report();
                        ui.close();
                    }
                    if sch_mode && ui.button(i18n::tr("回路図をSVGで保存…")).on_hover_text(i18n::tr("いま見えているシートを、拡大しても粗くならない図 (SVG) にします。ブラウザや Inkscape で開けて、ブラウザの印刷から PDF にもできます。選択やグリッドは入らず、電圧・電流の表示は、出ていればそのまま入ります")).clicked() {
                        self.sch.export_svg();
                        ui.close();
                    }
                    if sch_mode && ui.button(i18n::tr("回路図をPDFで保存…")).on_hover_text(i18n::tr("いま見えているシートを、1ページの PDF にします。印刷や提出、メールで送るのに使えます。文字は形(アウトライン)で入るので、どの環境でも同じ見た目ですが、PDF の中で文字の検索やコピーはできません。図枠は右下に入ります。選択やグリッドは入らず、電圧・電流の表示は、出ていればそのまま入ります")).clicked() {
                        self.sch.export_pdf();
                        ui.close();
                    }
                    if sch_mode && ui.button(i18n::tr("図枠 (タイトル・版・日付)…")).on_hover_text(i18n::tr("回路の名前・版・日付・作者を書いておきます。SVG に書き出すと、図の右下に枠で入ります")).clicked() {
                        self.sch.open_title_block();
                        ui.close();
                    }
                    if !sch_mode && ui.button(i18n::tr("ケースの図面 (DXF) から外形と穴を取り込む…")).on_hover_text(i18n::tr("ケースの CAD で描いた DXF (ASCII 形式) から、基板の外形 (線・円弧・ポリラインがつながって閉じた、いちばん大きい輪) と、その中の円 (取り付け穴) を取り込みます。外形の左下が (0, 0) になります。単位は図面の設定 (INSUNITS) から mm にします。「元に戻す」で戻せます")).clicked() {
                        self.board_ed.import_dxf();
                        ui.close();
                    }
                    if !sch_mode && ui.button(i18n::tr("基板の外形・穴・部品の位置をDXFで保存…")).on_hover_text(i18n::tr("基板の外形、取り付け穴、部品を囲む箱と部品番号を、DXF (mm) にします。ケースを設計する CAD (Fusion・FreeCAD・SolidWorks など) に渡して、基板が収まるか、穴の位置が合うかを確かめるのに使います。画面と同じ向き (上から見た形) で書き出します")).clicked() {
                        self.board_ed.export_dxf();
                        ui.close();
                    }
                    if !sch_mode && ui.button(i18n::tr("基板と部品の立体をSTEPで保存…")).on_hover_text(i18n::tr("基板 (外形を厚さ 1.6 mm に立ち上げ、取り付け穴とリード部品の穴をあけたもの) と、3D で見えている部品の立体を、STEP (mm) にします。ケースを設計する CAD (Fusion・FreeCAD・SolidWorks など) に読み込んで、ケースに収まるか・ぶつからないかを立体で確かめるのに使います。基板と部品はそれぞれ別の部品 (組み立て) になり、ケースの CAD で部品ごとに選んだり動かしたりできます。部品は部品番号の名前で、色も付きます。円柱・丸い穴・長穴は本当の曲面で書きます (メーカーの 3D の形は三角形のまま)。ビア・銅・シルクは入りません")).clicked() {
                        self.board_ed.export_step();
                        ui.close();
                    }
                    if !sch_mode {
                        for (label, side) in [("基板の表面をSVGで保存…", pcb_core::Side::Top), ("基板の裏面をSVGで保存…", pcb_core::Side::Bottom)] {
                            if ui.button(label).on_hover_text(i18n::tr("基板の絵を、拡大しても粗くならない図 (SVG) にします。銅・シルク・穴は、発注用の Gerber と同じデータから描くので、できあがりの姿です。記事・レポート・印刷に使えます。裏面は、基板を裏返して下から見た向きです")).clicked() {
                                self.board_ed.export_svg(side);
                                ui.close();
                            }
                        }
                        if ui.button(i18n::tr("原寸の確かめ用の図をSVGで保存…")).on_hover_text(i18n::tr("表の面のパッドと穴を原寸 (1:1) で、50 mm の目盛りをつけて白い紙に描きます。「実際のサイズ」(100 %) で印刷し、実物の部品を当てて、足とパッドが合うかを発注の前に確かめます")).clicked() {
                            self.board_ed.export_print_check(pcb_core::Side::Top);
                            ui.close();
                        }
                        ui.separator();
                        if ui.button(i18n::tr("発注の準備・製造ファイルの書き出し (Gerber / ドリル / BOM / 部品配置)…")).on_hover_text(i18n::tr("発注先を選んで、発注前のチェック・出来上がりの確認・Gerber などの書き出しを順に行う窓を開きます")).clicked() {
                            self.board_ed.open_order();
                            ui.close();
                        }
                    }
                });
                ui.menu_button(i18n::tr("編集"), |ui| {
                    if ui.add(egui::Button::new(i18n::tr("操作を探す…")).shortcut_text(crate::actions::action(crate::actions::Act::Palette).key)).on_hover_text(i18n::tr("名前や、したいことの言葉で、メニュー・解析・ツール・用語を探して実行します。キーも書いてあるので、使ううちに覚えられます")).clicked() {
                        self.run_act(crate::actions::Act::Palette);
                        ui.close();
                    }
                    if ui.add(egui::Button::new(i18n::tr("部品・ネットを探す…")).shortcut_text(crate::actions::action(crate::actions::Act::Find).key)).on_hover_text(i18n::tr("部品番号 (R1) やネットの名前 (VCC) で探して、回路図のその場所へ移ります")).clicked() {
                        self.run_act(crate::actions::Act::Find);
                        ui.close();
                    }
                    ui.separator();
                    if ui.button(i18n::tr("元に戻す (Ctrl+Z)")).on_hover_text(i18n::tr("直前の操作を取り消します")).clicked() {
                        if sch_mode { self.sch.undo() } else { self.board_ed.undo() }
                    }
                    if ui.button(i18n::tr("やり直し (Ctrl+Y)")).on_hover_text(i18n::tr("取り消した操作をやり直します")).clicked() {
                        if sch_mode { self.sch.redo() } else { self.board_ed.redo() }
                    }
                    ui.separator();
                    if ui.button(i18n::tr("回路図を整える")).on_hover_text(i18n::tr(crate::actions::action(crate::actions::Act::Tidy).desc)).clicked() {
                        self.mode = Mode::Schematic;
                        self.run_act(crate::actions::Act::Tidy);
                        ui.close();
                    }
                    let to_sheet = crate::actions::action(crate::actions::Act::ToSheet);
                    let why = if sch_mode { self.sch.why_not(crate::actions::Act::ToSheet) } else { Some("回路図のタブで使えます") };
                    let r = crate::widgets::unless(ui, why, egui::Button::new(i18n::tr(to_sheet.name))).on_hover_text(i18n::tr(to_sheet.desc));
                    if r.clicked() {
                        self.run_act(crate::actions::Act::ToSheet);
                        ui.close();
                    }
                    if ui.button(i18n::tr("設計の要件 (表)…")).on_hover_text(i18n::tr("ネットの役割・線幅・電流、近くに置く部品の組、離しておくものを、設計全体の表で書きます。基板に取り込むと、ネットクラス・自動配置・距離のチェックに使われます。回路図・基板のどちらからでも開けます")).clicked() {
                        self.mode = Mode::Schematic;
                        self.sch.open_requirements();
                        ui.close();
                    }
                });
                ui.menu_button(i18n::tr("学ぶ"), |ui| {
                    if ui.button(i18n::tr("学習パス (地図) を開く…")).on_hover_text(i18n::tr("学習パスの窓を開きます。パス (部品の素顔・安定化電源・Arduino 互換ボードなど) を切り替えて、レッスンの関係を樹形図の「学習の地図」で見られます。どこまで進んだかも残ります")).clicked() {
                        self.learn.open = true;
                        ui.close();
                    }
                    if ui.button(i18n::tr("最初の電源投入のガイド…")).on_hover_text(i18n::tr("組み立てた基板に初めて電源を入れるときの、電流制限の値と、正常なら流れる電流の範囲を、いまの回路図から出します。測った電流を入れると、多すぎ・少なすぎのときに疑う所を並べます")).clicked() {
                        self.power_on.open_for(&self.sch);
                        ui.close();
                    }
                    let live_tip = if self.sch.live_logic_active() { i18n::tr("動かすのをやめて、回路図の編集に戻ります (キャンバスの上の帯の「終わる」と同じ)") } else { i18n::tr("いまの回路図のデジタル回路を、スイッチをクリックして動かします。配線が High / Low の色になり、LED が光り、真理値表とロジックアナライザが出ます。クロック (パルスの電源) は、つまみの速さと「1 クロック」で動きます。動かしている間は編集できません") };
                    let live_label = if self.sch.live_logic_active() { i18n::tr("デジタル回路を動かすのをやめる") } else { i18n::tr("デジタル回路を動かしながら見る") };
                    if ui.button(live_label).on_hover_text(live_tip).clicked() {
                        if self.sch.live_logic_active() {
                            self.sch.stop_live_logic();
                        } else {
                            self.sch.start_live_logic();
                        }
                        self.mode = Mode::Schematic;
                        ui.close();
                    }
                    if ui.button(i18n::tr("抵抗の色を読む練習…")).on_hover_text(i18n::tr("リード線付き抵抗の色の帯 (カラーコード) を見て、抵抗値を答える練習です。4 本と 5 本の帯があり、間違えると、桁の違い・反対の端から読んだ、などを教えます")).clicked() {
                        self.color_practice.open_at(None);
                        ui.close();
                    }
                    if ui.button(i18n::tr("用語集・索引…")).on_hover_text(i18n::tr("電子回路の言葉と、このソフトの言葉を、読みと説明つきで引けます。語を選ぶと、その語が出てくるレッスンも分かります")).clicked() {
                        self.glossary.open = true;
                        ui.close();
                    }
                    ui.separator();
                    ui.label(i18n::tr("サンプル回路を動かしながら学べます (✔ = 完了)"));
                    // the lessons are many: one submenu per learning path, one per stage of it (the lessons no path lists come last)
                    let ids = schematic::lesson_ids();
                    let titles = schematic::lesson_titles();
                    let mut listed = vec![false; ids.len()];
                    let mut start = None;
                    let mut open_path: Option<&str> = None;
                    let mut lesson_button = |ui: &mut egui::Ui, i: usize| {
                        let mark = if self.progress.is_done(ids[i]) { "✔ " } else { "　 " };
                        if ui.button(format!("{mark}{}", i18n::tr(titles[i]))).clicked() {
                            start = Some(i);
                            ui.close();
                        }
                    };
                    for path in learn::PATHS {
                        ui.menu_button(i18n::tr(path.title), |ui| {
                            if ui.button(i18n::tr("🗺 学習の地図 (樹形図) を開く…")).on_hover_text(i18n::tr("このパスの、レッスンの関係を樹形図で見ます (学習パスの窓が開きます)")).clicked() {
                                open_path = Some(path.id);
                                ui.close();
                            }
                            ui.separator();
                            for stage in path.stages {
                                let lessons: Vec<usize> = stage.items.iter().filter_map(|it| match it.kind { learn::Kind::Lesson(id) => ids.iter().position(|x| *x == id), _ => None }).collect();
                                if lessons.is_empty() {
                                    continue;
                                }
                                let done = lessons.iter().filter(|&&i| self.progress.is_done(ids[i])).count();
                                ui.menu_button(format!("{} ({done}/{})", i18n::tr(stage.name), lessons.len()), |ui| {
                                    for &i in &lessons {
                                        lesson_button(ui, i);
                                    }
                                });
                            }
                        });
                        for stage in path.stages {
                            for it in stage.items {
                                if let learn::Kind::Lesson(id) = it.kind
                                    && let Some(i) = ids.iter().position(|x| *x == id)
                                {
                                    listed[i] = true;
                                }
                            }
                        }
                    }
                    let others: Vec<usize> = (0..ids.len()).filter(|&i| !listed[i]).collect();
                    if !others.is_empty() {
                        ui.menu_button(i18n::tr("そのほかのレッスン"), |ui| {
                            for &i in &others {
                                lesson_button(ui, i);
                            }
                        });
                    }
                    if let Some(id) = open_path {
                        self.learn.select(id);
                        self.learn.open = true;
                    }
                    if let Some(i) = start {
                        self.mode = Mode::Schematic;
                        self.sch.start_lesson(i);
                    }
                    ui.separator();
                    if ui.button(i18n::tr("値の決め方 (計算ツール)…")).on_hover_text(i18n::tr("LEDの抵抗・分圧・フィルタ・レギュレータ・トランジスタスイッチの値を、計算と注意点・故障パターンつきで決めます。部品の値は、勘ではなく計算で決められます。入力を変えると、結果・計算のしかた・注意点・壊れ方がすぐ下に出ます")).clicked() {
                        self.mode = Mode::Schematic;
                        self.sch.open_wizard(0);
                        ui.close();
                    }
                    if ui.button(i18n::tr("条件から部品を選ぶ…")).on_hover_text(i18n::tr("かかる電圧・流す電流・欲しい値を入れると、合う部品を、ちょうどよいものから順に並べます。コイル・コンデンサ・ヒューズ・MOSFET・トランジスタ・ダイオード・ツェナー・サージ保護・レギュレータ")).clicked() {
                        self.mode = Mode::Schematic;
                        self.sch.open_choose(None);
                        ui.close();
                    }
                    ui.separator();
                    ui.menu_button(i18n::tr("基板のレッスン"), |ui| {
                        let board_mark = if self.progress.is_done("board") { "✔ " } else { "　 " };
                        if ui.button(format!("{board_mark}{}", i18n::tr(board_editor::lesson::TITLE))).on_hover_text(i18n::tr("回路図から基板パターンを作り、発注用データを書き出すところまでの流れを体験します")).clicked() {
                            self.start_board_lesson(0);
                            ui.close();
                        }
                        let copper_mark = if self.progress.is_done(board_editor::lesson::COPPER_ID) { "✔ " } else { "　 " };
                        if ui.button(format!("{copper_mark}{}", i18n::tr(board_editor::lesson::COPPER_TITLE))).on_hover_text(i18n::tr("細い配線で電圧が落ちるのをシミュレーションで見て、電流から必要な太さを決めて直します")).clicked() {
                            self.start_board_lesson(1);
                            ui.close();
                        }
                        let fix_mark = if self.progress.is_done(board_editor::lesson::FIX_ID) { "✔ " } else { "　 " };
                        if ui.button(format!("{fix_mark}{}", i18n::tr(board_editor::lesson::FIX_TITLE))).on_hover_text(i18n::tr("わざと間違いのある基板を、発注前チェックの表示を頼りに直します (チャレンジ)")).clicked() {
                            self.start_board_lesson(2);
                            ui.close();
                        }
                        let arduino_mark = if self.progress.is_done(board_editor::lesson::ARDUINO_ID) { "✔ " } else { "　 " };
                        if ui.button(format!("{arduino_mark}{}", i18n::tr(board_editor::lesson::ARDUINO_TITLE))).on_hover_text(i18n::tr("マイコンの基板で、水晶とバイパスコンデンサを正しい場所へ寄せ、通らない配線の直し方も練習します")).clicked() {
                            self.start_board_lesson(3);
                            ui.close();
                        }
                        let usb_mark = if self.progress.is_done(board_editor::lesson::USB_ID) { "✔ " } else { "　 " };
                        if ui.button(format!("{usb_mark}{}", i18n::tr(board_editor::lesson::USB_TITLE))).on_hover_text(i18n::tr("USB の D+ / D- を、差動ペアとして、並べて同じ長さで配線します")).clicked() {
                            self.start_board_lesson(4);
                            ui.close();
                        }
                        let pairs_mark = if self.progress.is_done(board_editor::lesson::PAIRS_ID) { "✔ " } else { "　 " };
                        if ui.button(format!("{pairs_mark}{}", i18n::tr(board_editor::lesson::PAIRS_TITLE))).on_hover_text(i18n::tr("2 組の差動ペアを同じ長さにそろえます。蛇行は 2 本をいっしょに曲げるので、間隔が保たれます")).clicked() {
                            self.start_board_lesson(6);
                            ui.close();
                        }
                        let repair_mark = if self.progress.is_done(board_editor::lesson::REPAIR_ID) { "✔ " } else { "　 " };
                        if ui.button(format!("{repair_mark}{}", i18n::tr(board_editor::lesson::REPAIR_TITLE))).on_hover_text(i18n::tr("ちゃんと動く基板に、故障を 1 つ仕込みます。症状から原因を探して、点検の道具で確かめ、直します。何度でも、別の故障で練習できます")).clicked() {
                            self.start_board_lesson(7);
                            ui.close();
                        }
                        let mega_mark = if self.progress.is_done(board_editor::lesson::MEGA_ID) { "✔ " } else { "　 " };
                        if ui.button(format!("{mega_mark}{}", i18n::tr(board_editor::lesson::MEGA_TITLE))).on_hover_text(i18n::tr("自動配線が通せなかった 18 本の線が残った Arduino Mega 互換の基板を、手で仕上げます")).clicked() {
                            self.start_board_lesson(5);
                            ui.close();
                        }
                    });
                });
                ui.menu_button(i18n::tr("設定"), |ui| {
                    if ui.button(i18n::tr("設定…")).on_hover_text(i18n::tr("言語・画面の大きさ・ヒント・ホイール・自動保存・図枠の作者・基板のグリッドなど、次の起動にも残る設定の窓を開きます")).clicked() {
                        self.open_settings();
                        ui.close();
                    }
                    if ui.button(i18n::tr("シミュレーション設定…")).on_hover_text(i18n::tr("計算の精度や収束のしやすさを調整します。ふだんは変えなくて大丈夫です。「収束しませんでした」と出たとき、または結果の精度を上げたいときに調整します。変えたあとは、解析をもう一度実行してください (「自動で再計算」がオンなら自動で反映されます)。")).clicked() {
                        self.sch.show_sim_opts = true;
                        ui.close();
                    }
                    ui.separator();
                    // written in both languages on purpose, so it can be found whichever one is showing (the settings window has it too)
                    ui.horizontal(|ui| {
                        ui.label(i18n::tr("Language / 言語"));
                        let now = i18n::lang();
                        for (l, name) in [(i18n::Lang::Ja, "日本語"), (i18n::Lang::En, "English")] {
                            if ui.selectable_label(now == l, name).on_hover_text(i18n::tr("画面の言語 / The language of the screen (English is partly translated: untranslated text stays in Japanese)")).clicked() && now != l {
                                i18n::set_lang(l);
                                install_japanese_font(ui.ctx());
                                let file = prefs::Prefs::default_file();
                                if let Err(e) = (prefs::Prefs { lang: l.code().to_string(), ..prefs::Prefs::load(&file) }).save(&file) {
                                    self.sch.status = e;
                                }
                            }
                        }
                    });
                });
                ui.menu_button(i18n::tr("ヘルプ"), |ui| {
                    for (t, name, tip) in [
                        (help::HelpTab::Schematic, "回路図の操作", "部品の置き方・配線・選択・キー操作"),
                        (help::HelpTab::Waveform, "波形の操作", "ズーム・測定カーソル・信号の選び方"),
                        (help::HelpTab::Board, "基板の操作", "配置・配線・ビア・層の切り替え"),
                        (help::HelpTab::View3d, "3D表示の操作", "回す・動かす・拡大"),
                    ] {
                        if ui.button(name).on_hover_text(tip).clicked() {
                            self.help.show(t);
                            ui.close();
                        }
                    }
                    ui.separator();
                    ui.label(i18n::tr("F1 キーでも開けます"));
                });
                style::dom::scope(ui, "toolbar", |ui| self.top_toolbar(ui));
            });
            });
        });
        self.settings_window(ui.ctx());
        self.sch.settings_window(ui.ctx());
        self.sch.tran_ask_window(ui.ctx());
        if let Some(port) = self.sch.open_monitor.take() {
            self.bench_io.show(Some(&port));
        }
        self.bench_io.follow_load(self.sch.firmware_flash_port().as_deref());
        self.bench_io.window(ui.ctx());
        self.take_meter_readings();
        if std::mem::take(&mut self.sch.guide_request) {
            self.guide.show_for(&self.sch.sch);
        }
        match self.guide.window(ui.ctx(), &self.sch, &self.progress) {
            Some(guide::GuideAction::Open(k)) => {
                self.mode = Mode::Schematic;
                self.sch.open_check(k);
            }
            Some(guide::GuideAction::Lesson(id)) => {
                if self.confirm_unsaved_one(true, "レッスンを始めると、いまの回路図は閉じます。")
                    && let Some(i) = schematic::lesson_ids().iter().position(|l| *l == id)
                {
                    self.mode = Mode::Schematic;
                    self.sch.start_lesson(i);
                }
            }
            Some(guide::GuideAction::Challenge(id)) => {
                if self.confirm_unsaved_one(true, "チャレンジを始めると、いまの回路図は閉じます。") {
                    self.mode = Mode::Schematic;
                    self.sch.start_challenge(id, 0);
                }
            }
            None => {}
        }
        self.cat_frame(ui.ctx());
        self.sch.wizard_window(ui.ctx());
        self.sch.choose_window(ui.ctx());
        self.sch.requirements_window(ui.ctx());
        self.sch.title_block_window(ui.ctx());
        self.report_window(ui.ctx());
        self.version_window(ui.ctx());
        egui::Panel::bottom("status").show(ui, |ui| {
            style::dom::scope(ui, "panel#status", |ui| {
            // line 1: what just happened (left) and a rotating general tip (right); line 2: what to do next
            ui.spacing_mut().item_spacing.y = 4.0;
            ui.horizontal(|ui| {
                // something computing on another thread: a spinner, the seconds, how far, and "止める (Esc)" on the left
                if let Some(r) = self.sch.running()
                    && schematic::running::running_line(ui, &r)
                {
                    self.sch.stop_running();
                }
                let status = if self.mode == Mode::Board { &self.board_ed.status } else { &self.sch.status };
                let status = &i18n::tr_dyn(status);
                if self.show_hints {
                    // a long status keeps to two thirds of the line (the rest is the tip) and is read in full by pointing at it
                    let width = ui.available_width() * 0.66;
                    ui.scope(|ui| {
                        ui.set_max_width(width);
                        ui.add(egui::Label::new(status.as_str()).truncate()).on_hover_text(status.as_str());
                    });
                } else {
                    ui.label(status.as_str());
                }
                let dirty = self.dirty();
                let autosaved = self.autosaved_at.filter(|_| dirty).map(|t| t.elapsed().as_secs() / 60);
                let tips = self.show_hints && self.prefs.show_tips;
                if dirty || tips {
                    // rotate the general tips every 12 seconds
                    let t = ui.input(|i| i.time);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        // the right end: whether the work is saved (and when the autosave last kept a copy)
                        if dirty {
                            if let Some(m) = autosaved {
                                let when = if m == 0 { i18n::tr("自動保存 たった今").to_string() } else { i18n::trf!("自動保存 {m} 分前") };
                                ui.label(egui::RichText::new(when).weak()).on_hover_text(i18n::tr("保存していない作業は、設定の間隔で別の所にコピーしてあります。落ちても、次の起動で戻せます"));
                            }
                            ui.label(i18n::tr("保存していない変更があります")).on_hover_text(i18n::tr("Ctrl+S で保存します"));
                            ui.separator();
                        }
                        if !tips {
                            return;
                        }
                        ui.add(egui::Label::new(egui::RichText::new(i18n::trf!("豆知識: {}", i18n::tr(TIPS[(t / 12.0) as usize % TIPS.len()]))).weak()).truncate());
                    });
                    ui.request_repaint_after(std::time::Duration::from_secs(2));
                }
            });
            if self.show_hints {
                let hint = i18n::tr_dyn(&match self.mode {
                    Mode::Schematic => self.sch.hint(),
                    Mode::Board => self.board_ed.hint(),
                    Mode::Bench => self.bench_tab.hint(),
                    Mode::Proto => self.breadboard.hint(),
                });
                // the word "ヒント" carries the colour; the sentence is plain text so a long hint stays easy to read
                style::dom::scope(ui, "hint", |ui| {
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new(i18n::tr("ヒント")).strong().color(crate::theme::ok()));
                        ui.add(egui::Label::new(hint.as_str()).truncate()).on_hover_text(hint.as_str());
                    });
                });
            }
            });
        });
        if self.mode != Mode::Proto {
            // the buzzers sound only while their tab is shown
            self.breadboard.silence();
        }
        if self.mode == Mode::Proto {
            self.update_mates();
            egui::Panel::left("proto_steps").exact_size(panel_width()).resizable(false).frame(egui::Frame::side_top_panel(ui.style()).inner_margin(egui::Margin::symmetric(12, 8))).show(ui, |ui| style::dom::scope(ui, "panel#proto", |ui| self.breadboard.panel(ui, &mut self.sch)));
            if std::mem::take(&mut self.breadboard.want_live_logic) {
                if !self.sch.live_logic_active() {
                    self.sch.start_live_logic();
                }
                self.mode = Mode::Schematic;
            }
            let focus = self.sch.focus().part;
            egui::CentralPanel::default().show(ui, |ui| self.breadboard.canvas(ui, &mut self.sch, focus.as_deref()));
            self.breadboard.board3d_window(ui.ctx(), &mut self.sch);
            // the schematic in a small window to check the wiring against (a click on a part picks it on the board too)
            if self.breadboard.show_schematic {
                let mut open = true;
                let picked = egui::Window::new(i18n::tr("回路図"))
                    .id(egui::Id::new("proto_schematic"))
                    .open(&mut open)
                    .default_size([520.0, 360.0])
                    // at the bottom right, clear of the left panel's checks and the board's top left where it starts
                    .default_pos(ui.ctx().content_rect().right_bottom() - egui::vec2(540.0, 420.0))
                    .resizable(true)
                    .show(ui.ctx(), |ui| crate::widgets::window_body(ui, |ui| self.sch.preview(ui)))
                    .and_then(|r| r.inner)
                    .flatten();
                if let Some(r) = picked {
                    self.breadboard.picked = Some(r);
                }
                self.breadboard.show_schematic = open;
            }
            // a part picked on the breadboard is the one the schematic and the board show
            if let Some(p) = &self.breadboard.picked {
                let f = link::Focus::of_parts(vec![p.clone()]);
                if self.sch.linked != f {
                    self.sch.linked = f.clone();
                    self.board_ed.linked = f;
                }
            }
            return;
        }
        if self.mode == Mode::Bench {
            let from_panel = egui::Panel::left("bench_steps").exact_size(panel_width()).resizable(false).frame(egui::Frame::side_top_panel(ui.style()).inner_margin(egui::Margin::symmetric(12, 8))).show(ui, |ui| style::dom::scope(ui, "panel#bench", |ui| self.bench_tab.panel(ui, &mut self.sch, &self.board_ed.board, &mut self.power_on))).inner;
            let from_canvas = egui::CentralPanel::default().show(ui, |ui| self.bench_tab.canvas(ui, &self.board_ed.board, &self.sch, &self.power_on)).inner;
            if let Some(a) = from_panel.or(from_canvas) {
                self.bench_action(a);
            }
            return;
        }
        if self.mode == Mode::Schematic {
            egui::Panel::left("sch_tools").exact_size(panel_width()).resizable(false).frame(egui::Frame::side_top_panel(ui.style()).inner_margin(egui::Margin::symmetric(12, 8))).show(ui, |ui| style::dom::scope(ui, "panel#schematic", |ui| self.sch.side_panel(ui)));
            if self.sch.has_wave() {
                egui::Panel::bottom("wave").resizable(true).default_size(380.0).show(ui, |ui| style::dom::scope(ui, "panel#wave", |ui| self.sch.wave_panel(ui)));
            }
            egui::CentralPanel::default().show(ui, |ui| self.sch.canvas(ui));
            self.sch.lesson_window(ui.ctx());
            self.sch.challenge_window(ui.ctx());
            self.sch.part_popup_window(ui.ctx());
            return;
        }
        self.board_ed.sync_requirements(&mut self.sch);
        self.board_ed.note_schematic_diff(&self.sch);
        self.board_ed.dc_currents_ready = self.sch.dc_currents_ready();
        self.board_ed.order_window(ui.ctx());
        self.board_ed.net_window(ui.ctx());
        self.board_ed.net_table_window(ui.ctx());
        self.board_ed.field_window(ui.ctx());
        self.board_ed.map_window(ui.ctx());
        self.board_ed.creepage_window(ui.ctx());
        self.board_ed.accept_window(ui.ctx());
        self.board_ed.advice_window(ui.ctx());
        self.board_ed.view3d_window(ui.ctx());
        self.board_ed.lesson_window(ui.ctx());
        egui::Panel::left("board_tools").exact_size(panel_width()).resizable(false).show(ui, |ui| style::dom::scope(ui, "panel#board", |ui| self.board_ed.side_panel(ui, &self.sch)));
        egui::CentralPanel::default().show(ui, |ui| self.board_ed.canvas(ui));
    }
}

fn main() -> eframe::Result {
    install_crash_log();
    // the language: `--lang en`, else CCAD_LANG, else the saved setting
    let arg_lang = std::env::args().skip_while(|a| a != "--lang").nth(1).as_deref().and_then(i18n::Lang::parse);
    let saved_lang = i18n::Lang::parse(&prefs::Prefs::load(&prefs::Prefs::default_file()).lang);
    i18n::set_lang(arg_lang.or_else(i18n::lang_from_env).or(saved_lang).unwrap_or(i18n::Lang::Ja));
    if std::env::var_os("CCAD_I18N_MISSING").is_some() {
        i18n::record_missing();
    }
    // developer tool: compare the DC solution with ngspice, no window
    if xcheck::run_cli(&std::env::args().skip(1).collect::<Vec<_>>()) {
        return Ok(());
    }
    // multisampling is fixed when the window is made: read the setting before it (`--no-msaa` leaves it out for this start)
    let smooth_edges = prefs::Prefs::load(&prefs::Prefs::default_file()).smooth_edges && !std::env::args().any(|a| a == "--no-msaa");
    board_editor::set_multisampled(smooth_edges);
    let result = eframe::run_native(
        "circuitCad",
        eframe::NativeOptions {
            viewport: {
                let mut vp = egui::ViewportBuilder::default().with_maximized(true).with_title("circuitCad");
                if let Ok(icon) = eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png")) {
                    vp = vp.with_icon(icon);
                }
                vp
            },
            multisampling: if smooth_edges { 4 } else { 0 },
            ..Default::default()
        },
        Box::new(move |cc| {
            install_japanese_font(&cc.egui_ctx);
            // `--shot-zoom 0.55`: everything drawn smaller (a screenshot of a whole long panel)
            let args: Vec<String> = std::env::args().collect();
            if let Some(z) = args.iter().position(|a| a == "--shot-zoom").and_then(|i| args.get(i + 1)).and_then(|s| s.parse::<f32>().ok()) {
                cc.egui_ctx.set_zoom_factor(z);
            }
            // the 3D view draws on the GPU when the window is drawn with wgpu (the last pass draws into egui's own, multisampled or not)
            if let Some(rs) = &cc.wgpu_render_state {
                board_editor::view3d_gpu_init(rs, if smooth_edges { 4 } else { 1 });
            }
            let mut app = App::launched(&cc.egui_ctx, smooth_edges);
            let args: Vec<String> = std::env::args().skip(1).collect();
            apply_args(&mut app, &args);
            startup::apply_panel_theme(&cc.egui_ctx);
            // `--screenshot <file>` alone still counts as a plain launch (so the card can be checked on a screenshot)
            let opens_something = args.iter().enumerate().any(|(i, a)| a != "--screenshot" && a != "--lang" && a != "--paper" && a != "--light-panel" && a != "--cvd" && !(i > 0 && (args[i - 1] == "--screenshot" || args[i - 1] == "--lang")));
            // a launch that only takes a picture or opens the catalog leaves the user's last session alone
            let automated = args.iter().any(|a| a == "--screenshot" || a == "--catalog" || a == "--ui-svg");
            app.keep_session = !automated;
            if !automated && !args.iter().any(|a| a == "--form-drafts") {
                app.sch.part_drafts.use_dir(autosave::default_dir().with_file_name("part-drafts"));
            }
            let mut reopened = false;
            if !opens_something {
                app.look_for_recovery();
                // the files and tab of the last close (unsaved work: the recovery question comes first)
                reopened = !automated && app.recovery.is_none() && app.reopen_last_session();
            }
            app.welcome = app.welcome || !opens_something && !reopened && app.recovery.is_none() && app.progress.needs_welcome();
            Ok(Box::new(app))
        }),
    );
    // CCAD_I18N_MISSING=<file>: the Japanese texts shown without English, for the table (docs/code-notes/i18n.md)
    if let Some(file) = std::env::var_os("CCAD_I18N_MISSING").filter(|f| f != "1") {
        let _ = std::fs::write(file, i18n::missing().join("
---
"));
    }
    result
}
