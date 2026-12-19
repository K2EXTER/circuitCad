//! The files and the tab open when the app was closed (`session.json`, next to `settings.json`), opened again at the next plain
//! launch (the settings' 「前回開いていたファイルとタブを開き直す」, 候補 Z10). Only saved files are named: unsaved work comes back
//! through the autosave's recovery question (`autosave.rs`), which is asked first; after its 「捨てる」 the saved files are opened.

use super::*;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Session {
    pub project: Option<PathBuf>,
    pub sch_path: Option<PathBuf>,
    pub board_path: Option<PathBuf>,
    /// "schematic", "proto", "board" or "bench".
    pub mode: String,
    /// The schematic sheet shown (from 0).
    pub sheet: usize,
}

pub(super) fn default_file() -> PathBuf {
    part_lib::default_dir().parent().map_or_else(|| PathBuf::from("session.json"), |d| d.join("session.json"))
}

fn mode_key(m: Mode) -> &'static str {
    match m {
        Mode::Schematic => "schematic",
        Mode::Proto => "proto",
        Mode::Board => "board",
        Mode::Bench => "bench",
    }
}

fn mode_of(key: &str) -> Option<Mode> {
    Some(match key {
        "schematic" => Mode::Schematic,
        "proto" => Mode::Proto,
        "board" => Mode::Board,
        "bench" => Mode::Bench,
        _ => return None,
    })
}

impl Session {
    /// Nothing to open again (a new sheet never saved).
    pub fn is_empty(&self) -> bool {
        self.project.is_none() && self.sch_path.is_none() && self.board_path.is_none()
    }

    pub fn save(&self, file: &Path) -> Result<(), String> {
        let p = |x: &Option<PathBuf>| x.as_ref().map(|p| p.to_string_lossy().into_owned());
        let json = serde_json::json!({ "project": p(&self.project), "sch_path": p(&self.sch_path), "board_path": p(&self.board_path), "mode": self.mode, "sheet": self.sheet });
        file.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|_| std::fs::write(file, json.to_string())).map_err(|e| e.to_string())
    }

    /// A missing or broken file: nothing.
    pub fn load(file: &Path) -> Option<Self> {
        let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(file).ok()?).ok()?;
        let path = |k: &str| v.get(k).and_then(|s| s.as_str()).filter(|s| !s.is_empty()).map(PathBuf::from);
        let s = Self { project: path("project"), sch_path: path("sch_path"), board_path: path("board_path"), mode: v.get("mode").and_then(|m| m.as_str()).unwrap_or_default().to_string(), sheet: v.get("sheet").and_then(|n| n.as_u64()).unwrap_or(0) as usize };
        (!s.is_empty()).then_some(s)
    }
}

impl App {
    /// What is open now (the paths of saved files only).
    pub(super) fn current_session(&self) -> Session {
        // a project holds both halves: its own path is enough
        let (sch_path, board_path) = if self.project.is_some() { (None, None) } else { (self.sch.path.clone(), self.board_ed.path.clone()) };
        Session { project: self.project.clone(), sch_path, board_path, mode: mode_key(self.mode).to_string(), sheet: self.sch.sch.active_sheet }
    }

    /// At the close of the window. A launch for a screenshot or the catalog does not count (it would replace the user's own).
    pub(super) fn remember_session(&self) {
        if !self.keep_session {
            return;
        }
        let file = default_file();
        let s = self.current_session();
        if s.is_empty() {
            let _ = std::fs::remove_file(&file);
        } else {
            let _ = s.save(&file);
        }
    }

    /// Open the last session's files and tab, when the setting is on. True when something was opened.
    pub(super) fn reopen_last_session(&mut self) -> bool {
        if !self.prefs.reopen_last {
            return false;
        }
        let Some(s) = Session::load(&default_file()) else { return false };
        self.reopen(&s)
    }

    pub(super) fn reopen(&mut self, s: &Session) -> bool {
        let mut opened = vec![];
        let mut missing = vec![];
        let name = |p: &Path| p.file_name().map_or_else(|| p.display().to_string(), |n| n.to_string_lossy().into_owned());
        if let Some(p) = &s.project {
            if p.is_file() {
                self.load_project(p.clone());
                opened.push(name(p));
            } else {
                missing.push(name(p));
            }
        } else {
            if let Some(p) = &s.sch_path {
                if p.is_file() {
                    self.sch.load_path(p.clone());
                    opened.push(name(p));
                } else {
                    missing.push(name(p));
                }
            }
            if let Some(p) = &s.board_path {
                if p.is_file() {
                    self.board_ed.load_path(p.clone());
                    opened.push(name(p));
                } else {
                    missing.push(name(p));
                }
            }
        }
        if opened.is_empty() {
            if !missing.is_empty() {
                self.sch.status = i18n::trf!("前回開いていたファイルが見つかりませんでした (動かしたか消した): {}", missing.join("、")).to_string();
            }
            return false;
        }
        if s.sheet > 0 && s.sheet < self.sch.sch.sheet_count() {
            self.sch.show_sheet(s.sheet);
        }
        // the tab: a board tab without a board (its file gone) falls back to the schematic
        let mode = mode_of(&s.mode).unwrap_or(Mode::Schematic);
        let has_board = s.project.is_some() || self.board_ed.path.is_some();
        self.mode = if mode == Mode::Board && !has_board { Mode::Schematic } else { mode };
        let mut msg = i18n::trf!("前回の続きを開きました: {} (設定の「ファイル」で切れます)", opened.join("、")).to_string();
        if !missing.is_empty() {
            msg += &i18n::trf!("。見つからなかったもの: {}", missing.join("、"));
        }
        self.sch.status = msg.clone();
        self.board_ed.status = msg;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("ccad-session-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn round_trip_and_nothing_to_open() {
        let d = temp("rt");
        let f = d.join("session.json");
        assert_eq!(Session::load(&f), None, "no file");
        let s = Session { project: None, sch_path: Some("a.schjson".into()), board_path: Some("b.pcbjson".into()), mode: "board".into(), sheet: 2 };
        s.save(&f).unwrap();
        assert_eq!(Session::load(&f), Some(s));
        Session::default().save(&f).unwrap();
        assert_eq!(Session::load(&f), None, "nothing named: nothing to open");
        std::fs::write(&f, "not json").unwrap();
        assert_eq!(Session::load(&f), None);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn the_saved_sheet_and_tab_come_back() {
        let d = temp("reopen");
        let sheet = d.join("mine.schjson");
        let mut ed = SchEditor::default();
        ed.sch.labels.push(sch_core::Label { pos: Default::default(), text: "VOUT".into() });
        std::fs::write(&sheet, serde_json::to_string(&ed.sch).unwrap()).unwrap();
        let mut app = App::default();
        let s = Session { sch_path: Some(sheet.clone()), board_path: Some(d.join("gone.pcbjson")), mode: "board".into(), ..Default::default() };
        assert!(app.reopen(&s));
        assert_eq!(app.sch.path.as_deref(), Some(sheet.as_path()));
        assert_eq!(app.sch.sch.labels.len(), 1);
        assert!(!app.sch.dirty(), "a file opened again is as saved");
        assert!(app.mode == Mode::Schematic, "the board's file is gone: the schematic tab");
        assert!(app.sch.status.contains("gone.pcbjson"), "what was not found is said: {}", app.sch.status);
        // what is open is what the next close writes
        let now = app.current_session();
        assert_eq!((now.sch_path, now.board_path, now.mode.as_str()), (Some(sheet), None, "schematic"));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn nothing_found_opens_nothing() {
        let d = temp("gone");
        let mut app = App::default();
        assert!(!app.reopen(&Session { project: Some(d.join("gone.ccproj")), mode: "proto".into(), ..Default::default() }));
        assert!(app.mode == Mode::Schematic && app.project.is_none());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn screenshots_do_not_replace_the_session() {
        let app = App::default();
        assert!(!app.keep_session, "only a real launch keeps the session");
    }
}
