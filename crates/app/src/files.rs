use super::*;

/// What the user answered to "there are unsaved changes".
#[derive(PartialEq)]
pub(super) enum Ask {
    Save,
    Discard,
    Cancel,
}

pub(super) fn ask_unsaved(what: &str) -> Ask {
    let r = rfd::MessageDialog::new()
        .set_level(rfd::MessageLevel::Warning)
        .set_title("保存していない変更があります")
        .set_description(format!("{what}\n\nはい: 保存してから続ける\nいいえ: 保存せずに続ける (変更は失われます)\nキャンセル: やめる"))
        .set_buttons(rfd::MessageButtons::YesNoCancel)
        .show();
    match r {
        rfd::MessageDialogResult::Yes => Ask::Save,
        rfd::MessageDialogResult::No => Ask::Discard,
        _ => Ask::Cancel,
    }
}

impl App {
    /// Has the schematic or the board changed since it was last saved or opened?
    pub(super) fn dirty(&self) -> bool {
        self.sch.dirty() || self.board_ed.dirty() || self.system_dirty
    }

    /// The window's title, as most Windows programs write it: `*name.schjson - circuitCad` (`*` = changes not saved). The name is the
    /// project's when one is open, else the file of the tab shown (the board's on the board tab), else 無題.
    pub(super) fn update_window_title(&mut self, ctx: &egui::Context) {
        let path = self.project.as_ref().or(if self.mode == Mode::Board { self.board_ed.path.as_ref() } else { self.sch.path.as_ref() });
        let name = match path.and_then(|p| p.file_name()) {
            Some(n) => n.to_string_lossy().into_owned(),
            None => i18n::tr("無題").to_string(),
        };
        let title = format!("{}{name} - circuitCad", if self.dirty() { "*" } else { "" });
        if title != self.window_title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.window_title = title;
        }
    }

    /// Before the work is thrown away (open, new, close): when something is unsaved, ask. True = go on.
    pub(super) fn confirm_unsaved(&mut self, what: &str) -> bool {
        if !self.dirty() {
            return true;
        }
        match ask_unsaved(&format!("回路図か基板に、保存していない変更があります。{what}")) {
            Ask::Cancel => false,
            Ask::Discard => true,
            Ask::Save => {
                self.save_everything();
                !self.dirty()
            }
        }
    }

    /// Like `confirm_unsaved`, for one editor only ("新規" and "開く" of the schematic or of the board).
    pub(super) fn confirm_unsaved_one(&mut self, schematic: bool, what: &str) -> bool {
        let dirty = if schematic { self.sch.dirty() } else { self.board_ed.dirty() };
        if !dirty {
            return true;
        }
        match ask_unsaved(&format!("{}に、保存していない変更があります。{what}", if schematic { "回路図" } else { "基板" })) {
            Ask::Cancel => false,
            Ask::Discard => true,
            Ask::Save => {
                if schematic { self.sch.save(false) } else { self.board_ed.save(false) }
                !(if schematic { self.sch.dirty() } else { self.board_ed.dirty() })
            }
        }
    }

    /// Save what changed: the project when there is one (or nothing was saved to its own file yet),
    /// else the schematic and the board to their own files.
    pub(super) fn save_everything(&mut self) {
        if self.project.is_some() || (self.sch.path.is_none() && self.board_ed.path.is_none()) {
            self.save_project(false);
        } else {
            if self.sch.dirty() {
                self.sch.save(false);
            }
            if self.board_ed.dirty() {
                self.board_ed.save(false);
            }
        }
    }

    /// Is the work one project: a `.ccproj` open, or several boards (only a project holds them)? Then 保存 writes it all, the
    /// schematic and the board together, whichever tab is shown.
    pub(super) fn is_project(&self) -> bool {
        self.project.is_some() || self.system.names.len() > 1
    }

    /// What 保存 writes, said for the menu and the hovers: the project, or the file of the tab shown.
    pub(super) fn save_target(&self) -> String {
        let name = |p: &Option<std::path::PathBuf>| p.as_ref().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned());
        if self.is_project() {
            match name(&self.project) {
                Some(n) => i18n::trf!("プロジェクト {n} (回路図と基板をまとめて)"),
                None => i18n::tr("プロジェクト (回路図と基板をまとめて。保存先を選びます)").to_string(),
            }
        } else if self.mode == Mode::Board {
            match name(&self.board_ed.path) {
                Some(n) => i18n::trf!("基板 {n} (回路図は別のファイル)"),
                None => i18n::tr("基板だけ (.pcbjson。保存先を選びます)").to_string(),
            }
        } else {
            match name(&self.sch.path) {
                Some(n) => i18n::trf!("回路図 {n} (基板は別のファイル)"),
                None => i18n::tr("回路図だけ (.schjson。保存先を選びます)").to_string(),
            }
        }
    }

    /// 保存 and 名前を付けて保存 (the menu, the toolbar, Ctrl+S): the project when the work is one, else the tab's own file (the
    /// proto and bench tabs keep theirs in the schematic's).
    pub(super) fn save_current(&mut self, as_new: bool) {
        if self.is_project() {
            self.save_project(as_new);
        } else if self.mode == Mode::Board {
            self.board_ed.save(as_new);
        } else {
            self.sch.save(as_new);
        }
    }

    /// 新規: in a project, everything starts over and the project is left (so a later 保存 cannot write an empty schematic over
    /// it); else the tab's own drawing is emptied.
    pub(super) fn new_current(&mut self) {
        if self.is_project() {
            if self.confirm_unsaved("新規にすると、いまのプロジェクトの回路図と基板は消えます (ファイルはそのまま)。") {
                self.leave_project();
                self.sch.new_file();
                self.board_ed.new_file();
            }
        } else {
            let sch_mode = self.mode != Mode::Board;
            if self.confirm_unsaved_one(sch_mode, "新規にすると、いまの図は消えます。") {
                if sch_mode { self.sch.new_file() } else { self.board_ed.new_file() }
            }
        }
    }

    /// The editors hold the project's sheet and board as they are now (opened, saved, another board of it switched to).
    pub(super) fn note_project_docs(&mut self) {
        self.project_docs = (self.sch.doc, self.board_ed.doc);
    }

    /// A sheet or a board put in the editors from elsewhere (a sample, a lesson, an import) is not the project's: leave it, so 保存
    /// does not write it over the project's file.
    pub(super) fn follow_project(&mut self) {
        if self.project.is_some() && (self.sch.doc, self.board_ed.doc) != self.project_docs {
            self.leave_project();
            self.sch.status = format!("{} {}", self.sch.status, i18n::tr("(プロジェクトから離れました。プロジェクトのファイルはそのままです)"));
        }
    }

    /// The work is no longer the project's: 保存 goes to the files of the schematic and the board again.
    fn leave_project(&mut self) {
        self.project = None;
        self.system = project::System::default();
        self.system_dirty = false;
        self.histories.clear();
        self.refresh_stack();
    }

    /// 開く (Ctrl+O): one dialog for a project, a schematic or a board; what is open is asked about first when it would be lost.
    pub(super) fn open_any(&mut self) {
        let Some(p) = rfd::FileDialog::new()
            .add_filter("circuitCad のファイル", &[project::EXTENSION, "schjson", "pcbjson"])
            .add_filter("プロジェクト (回路図と基板)", &[project::EXTENSION])
            .add_filter("回路図", &["schjson"])
            .add_filter("基板", &["pcbjson"])
            .pick_file()
        else {
            return;
        };
        self.open_path(p);
    }

    /// Opens one file by its kind (`open_any`).
    pub(super) fn open_path(&mut self, p: std::path::PathBuf) {
        let ext = p.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
        if ext == project::EXTENSION {
            if self.confirm_unsaved("プロジェクトを開くと、いまの回路図と基板は置き換わります。") {
                self.load_project(p);
            }
            return;
        }
        let schematic = ext != "pcbjson";
        // a file of its own takes the work out of the project: what the project would lose is asked about
        let go = if self.is_project() {
            self.confirm_unsaved("ファイルを 1 つ開くと、いまのプロジェクトから離れます (プロジェクトのファイルはそのまま)。")
        } else {
            self.confirm_unsaved_one(schematic, "開くと、いまの図は置き換わります。")
        };
        if !go {
            return;
        }
        if self.is_project() {
            self.leave_project();
        }
        if schematic {
            self.sch.load_path(p);
            self.mode = Mode::Schematic;
        } else {
            self.board_ed.load_path(p);
            self.mode = Mode::Board;
        }
    }

    /// Save the schematic and the board together; asks for the file when there is none yet or `as_new`.
    pub(super) fn save_project(&mut self, as_new: bool) {
        let path = if as_new || self.project.is_none() {
            let name = if self.board_ed.board.name.is_empty() { "project".to_string() } else { self.board_ed.board.name.clone() };
            rfd::FileDialog::new().add_filter("circuitCad プロジェクト", &[project::EXTENSION]).set_file_name(format!("{name}.{}", project::EXTENSION)).save_file()
        } else {
            self.project.clone()
        };
        let Some(p) = path else { return };
        let msg = match project::save_system(&p, &self.current_design(), &self.system) {
            Ok(()) => {
                self.project = Some(p.clone());
                self.note_project_docs();
                self.sch.mark_saved();
                self.board_ed.mark_saved();
                self.system_dirty = false;
                format!("プロジェクトを保存しました (回路図と基板): {}", p.display())
            }
            Err(e) => format!("プロジェクトを保存できませんでした: {e}。保存先のフォルダに書き込めるか確認してください"),
        };
        self.sch.status = msg.clone();
        self.board_ed.status = msg;
    }

    pub(super) fn load_project(&mut self, p: std::path::PathBuf) {
        let msg = match project::load(&p) {
            Ok(pr) => {
                self.sch.adopt(pr.schematic, None);
                self.sch.set_spec_items(&pr.specs);
                self.sch.set_bench(pr.bench);
                self.sch.set_sheet_settings(pr.settings);
                self.board_ed.adopt(pr.board, None);
                self.system = pr.system;
                self.system_dirty = false;
                self.histories.clear();
                self.refresh_stack();
                self.project = Some(p.clone());
                self.note_project_docs();
                if self.system.names.len() > 1 {
                    format!("プロジェクトを開きました ({} 枚の基板。いまは「{}」): {}", self.system.names.len(), self.system.names[self.system.active], p.display())
                } else {
                    format!("プロジェクトを開きました: {}", p.display())
                }
            }
            Err(e) => format!("プロジェクトを開けませんでした: {e}"),
        };
        self.sch.status = msg.clone();
        self.board_ed.status = msg;
    }

    /// Opens a board lesson: 0 = schematic to order files (with its sample circuit), 1 = copper width and voltage drop,
    /// 2 = the pre-order check challenge (each with its sample project), 3 = the placement lesson of the Arduino-compatible board, 4 = the USB differential pair lesson, 5 = the Mega board to finish by hand, 6 = bringing differential pairs to the same length, 7 = the repair practice.
    pub(super) fn start_board_lesson(&mut self, which: usize) {
        self.mode = Mode::Board;
        if which == 7 {
            match serde_json::from_str::<pcb_core::Board>(board_editor::BoardEditor::repair_lesson_board()) {
                Ok(b) if self.sch.load_sample(board_editor::BoardEditor::repair_lesson_circuit()) => {
                    self.board_ed.adopt(b, None);
                    self.board_ed.start_repair_lesson();
                }
                _ => self.board_ed.status = "レッスンの基板を読み込めませんでした".into(),
            }
            return;
        }
        if which == 6 {
            match serde_json::from_str::<pcb_core::Board>(board_editor::BoardEditor::pairs_lesson_board()) {
                Ok(b) if self.sch.load_sample(board_editor::BoardEditor::pairs_lesson_circuit()) => {
                    self.board_ed.adopt(b, None);
                    self.board_ed.start_pairs_lesson();
                }
                _ => self.board_ed.status = "レッスンの基板を読み込めませんでした".into(),
            }
            return;
        }
        if which == 5 {
            match serde_json::from_str::<pcb_core::Board>(board_editor::BoardEditor::mega_lesson_board()) {
                Ok(b) if self.sch.load_sample(board_editor::BoardEditor::mega_lesson_circuit()) => {
                    self.board_ed.adopt(b, None);
                    self.board_ed.start_mega_lesson();
                }
                _ => self.board_ed.status = "レッスンの基板を読み込めませんでした".into(),
            }
            return;
        }
        if which == 4 {
            if !self.sch.load_sample(board_editor::BoardEditor::usb_lesson_circuit()) {
                self.board_ed.status = "レッスンの回路を読み込めませんでした".into();
            } else {
                self.board_ed.start_usb_lesson();
            }
            return;
        }
        if which == 3 {
            if !self.sch.load_sample(board_editor::BoardEditor::arduino_lesson_circuit()) {
                self.board_ed.status = "レッスンの回路を読み込めませんでした".into();
            } else {
                self.board_ed.start_arduino_lesson();
            }
            return;
        }
        if which == 1 || which == 2 {
            let text = if which == 1 { board_editor::BoardEditor::copper_lesson_project() } else { board_editor::BoardEditor::fix_lesson_project() };
            match project::parse(text) {
                Ok(pr) => {
                    self.sch.adopt(pr.schematic, None);
                    self.sch.wiring.clear();
                    self.sch.couplings.clear();
                    self.sch.heat_copper.clear();
                    self.board_ed.adopt(pr.board, None);
                    self.project = None;
                    if which == 1 {
                        self.board_ed.start_copper_lesson();
                    } else {
                        self.board_ed.start_fix_lesson();
                    }
                }
                Err(e) => self.board_ed.status = format!("レッスンのプロジェクトを読み込めませんでした: {e}"),
            }
            return;
        }
        if !self.sch.load_sample(board_editor::BoardEditor::lesson_circuit()) {
            self.board_ed.status = "レッスンの回路を読み込めませんでした".into();
        } else {
            self.board_ed.start_lesson();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 保存 follows one rule: in a project it writes the project whichever tab is shown; out of one, the tab's own file. A sheet put in
    /// from elsewhere (a sample) takes the work out of the project, so 保存 cannot write the sample over the project's file.
    #[test]
    fn save_goes_to_the_project_while_the_work_is_one() {
        let dir = std::env::temp_dir().join(format!("ccad_save_rule_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("a.ccproj");
        let mut app = App::default();
        assert!(!app.is_project());
        assert!(app.save_target().starts_with("回路図"), "{}", app.save_target());
        app.mode = Mode::Board;
        assert!(app.save_target().starts_with("基板"), "{}", app.save_target());
        // a project, opened: the target is the project on every tab, and the board's changes are saved with it
        project::save_system(&file, &app.current_design(), &app.system).unwrap();
        app.load_project(file.clone());
        app.follow_project();
        assert!(app.is_project());
        for mode in [Mode::Schematic, Mode::Board, Mode::Proto] {
            app.mode = mode;
            assert!(app.save_target().contains("a.ccproj"), "{}", app.save_target());
        }
        app.board_ed.board.name = "changed".into();
        app.save_current(false);
        assert_eq!(project::load(&file).unwrap().board.name, "changed");
        // a sample in the schematic: the project is left, its file stays as it was
        app.mode = Mode::Schematic;
        assert!(app.sch.open_sample(crate::samples::SAMPLES[0].title, crate::samples::SAMPLES[0].json));
        app.follow_project();
        assert!(!app.is_project());
        assert!(app.save_target().starts_with("回路図"), "{}", app.save_target());
        assert!(project::load(&file).unwrap().schematic.components.is_empty());
        std::fs::remove_dir_all(&dir).ok();
    }
}
