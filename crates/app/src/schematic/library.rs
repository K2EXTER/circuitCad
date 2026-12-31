//! Loading and importing library parts.

use super::*;

const PREFS_FILE: &str = "favorites.json";
const RECENT_MAX: usize = 8;

/// Which library parts the learner starred and placed last. Kept by part name in `favorites.json` beside the parts.
#[derive(Default, Clone)]
pub(super) struct LibPrefs {
    pub fav: Vec<String>,
    pub recent: Vec<String>,
}

impl LibPrefs {
    pub fn load(dir: &Path) -> Self {
        let v: serde_json::Value = std::fs::read_to_string(dir.join(PREFS_FILE)).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
        let list = |k: &str| v[k].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default();
        Self { fav: list("fav"), recent: list("recent") }
    }

    pub fn save(&self, dir: &Path) {
        if let Ok(s) = serde_json::to_string_pretty(&serde_json::json!({ "fav": self.fav, "recent": self.recent })) {
            let _ = std::fs::write(dir.join(PREFS_FILE), s);
        }
    }

    pub fn is_fav(&self, name: &str) -> bool {
        self.fav.iter().any(|n| n == name)
    }

    pub fn toggle_fav(&mut self, name: &str) {
        match self.fav.iter().position(|n| n == name) {
            Some(i) => {
                self.fav.remove(i);
            }
            None => self.fav.push(name.to_string()),
        }
    }

    pub fn touch(&mut self, name: &str) {
        self.recent.retain(|n| n != name);
        self.recent.insert(0, name.to_string());
        self.recent.truncate(RECENT_MAX);
    }
}

impl SchEditor {
    /// Opens the library folder in the file manager (made first when it is not there yet).
    pub(super) fn open_library_folder(&mut self) {
        let _ = std::fs::create_dir_all(&self.lib.dir);
        let opener = if cfg!(windows) { "explorer" } else if cfg!(target_os = "macos") { "open" } else { "xdg-open" };
        if let Err(e) = std::process::Command::new(opener).arg(&self.lib.dir).spawn() {
            self.status = format!("フォルダを開けませんでした: {e}。場所は {} です", self.lib.dir.display());
        }
    }

    pub(super) fn reload_library(&mut self) {
        let (lib, errs) = part_lib::load_library(&self.lib.dir);
        self.library = std::sync::Arc::new(lib);
        self.lib_rev += 1;
        self.lib.errors = errs;
        self.place_lib = None;
    }

    /// Remove the part from the library folder (the files, and its star and place in the recent list).
    pub(super) fn delete_library_part(&mut self, name: &str) {
        self.status = match part_lib::remove(&self.lib.dir, name) {
            Ok(0) => format!("{name} のファイルが見つかりませんでした。「再読み込み」を押してから、もう一度ためしてください"),
            Ok(_) => {
                self.lib.prefs.fav.retain(|n| n != name);
                self.lib.prefs.recent.retain(|n| n != name);
                self.lib.prefs.save(&self.lib.dir);
                self.reload_library();
                format!("ライブラリから削除しました: {name} (回路図に置いた部品は、そのまま残ります)")
            }
            Err(e) => format!("削除できませんでした: {e}"),
        };
    }

    pub(super) fn import_part_json(&mut self) {
        let Some(p) = rfd::FileDialog::new().add_filter("部品 (1 ファイルのまとめ・部品定義 JSON)", &[part_lib::bundle::SUFFIX, "json"]).pick_file() else { return };
        self.import_part_file(&p);
    }

    /// Adds the part of a `.ccpart` bundle (its STEP into the library's `step` folder) or of a part's JSON to the library.
    pub fn import_part_file(&mut self, p: &std::path::Path) {
        let lib_dir = self.lib.dir.clone();
        let def: Result<PartDef, String> = std::fs::read_to_string(p).map_err(|e| e.to_string()).and_then(|s| part_lib::bundle::read(&s, &lib_dir));
        self.status = match def {
            Err(e) => format!("読み込み失敗: {e}"),
            Ok(d) => match d.validate().into_iter().find(|i| i.error) {
                Some(i) => format!("{} に問題があります: {}", d.name, i.message),
                None => match part_lib::save(&self.lib.dir, &d) {
                    Ok(_) => {
                        self.reload_library();
                        format!("ライブラリに追加しました: {}", d.name)
                    }
                    Err(e) => format!("保存失敗: {e}"),
                },
            },
        };
    }

    /// Writes the part as one file to hand on (候補 Q11): its JSON with its maker's STEP inside (`part_lib::bundle`).
    pub(super) fn export_part_bundle(&mut self, def: &PartDef) {
        let file = format!("{}.{}", def.name.replace(['/', '\\', ':', '*', '?', '"', '<', '>', '|'], "_"), part_lib::bundle::SUFFIX);
        let Some(p) = rfd::FileDialog::new().add_filter("部品のまとめ", &[part_lib::bundle::SUFFIX]).set_file_name(&file).save_file() else { return };
        self.status = match std::fs::write(&p, part_lib::bundle::write(def)) {
            Ok(()) => format!("{} を書き出しました: {} (部品・モデル・3D・データシートの版と値。PDF は入りません)", def.name, p.display()),
            Err(e) => format!("書き出せませんでした: {e}"),
        };
    }

    /// Put a library part on the cursor, and remember it as recently used.
    /// Opens the library list with the part `name` chosen (`--lib-part`). A series' name picks its part of `value` (or of its
    /// default value), and `value` is left in the card's field even when the series does not make it.
    pub fn open_library_part(&mut self, name: &str, value: &str) {
        let target = match part_lib::series::by_name(name) {
            Some(s) => {
                let v = part_lib::series::parse_ohms(value).and_then(|v| s.nearest(v)).map_or(s.default_value(), |(x, _)| x);
                s.part_name(v)
            }
            None => name.to_string(),
        };
        if let Some(i) = self.library.iter().position(|d| d.name.eq_ignore_ascii_case(&target)) {
            self.lib.open = true;
            self.basic_open = false;
            // not choose_library_part: a screenshot run must not add to the user's recent parts
            self.tool = Tool::Place;
            self.place_lib = Some(i);
            self.pending = None;
            if let Some((_, v)) = part_lib::series::member(&target) {
                self.series_value = part_lib::series::ohms_text(v);
            }
            if !value.is_empty() {
                self.series_value = value.to_string();
            }
        }
    }

    /// Opens the library list with `text` in its search box (`--lib-search`).
    pub fn set_library_search(&mut self, text: &str) {
        self.lib.open = true;
        self.basic_open = false;
        self.lib.filter = text.to_string();
    }

    pub(super) fn choose_library_part(&mut self, i: usize) {
        self.tool = Tool::Place;
        self.place_lib = Some(i);
        self.pending = None;
        if let Some(d) = self.library.get(i) {
            let name = d.name.clone();
            if let Some((_, v)) = part_lib::series::member(&name) {
                self.series_value = part_lib::series::ohms_text(v);
            }
            self.lib.prefs.touch(&name);
            self.lib.prefs.save(&self.lib.dir);
        }
    }
}

/// The parts library as read from its folder, and the state of the library list.
pub(crate) struct LibUi {
    pub(super) errors: Vec<String>,
    pub(super) dir: PathBuf,
    pub(super) filter: String,
    /// Library category shown (empty = all).
    pub(super) cat: String,
    /// Only parts that have a simulation model.
    pub(super) sim_only: bool,
    /// Favorite and recently placed library parts (saved next to the library).
    pub(super) prefs: library::LibPrefs,
    pub(super) open: bool,
    /// What the part lists need from the whole library, made once per library (`panel/parts.rs`).
    pub(super) index: Option<std::sync::Arc<panel::parts::LibIndex>>,
    /// The library part the learner pressed 削除 for and has not yet confirmed.
    pub(super) delete: Option<String>,
    /// The window that makes or changes a series of one's own.
    pub(super) series_form: Option<series_form::SeriesForm>,
    /// "条件から部品を選ぶ" (`choose_ui.rs`).
    pub(super) choose: choose_ui::ChooseUi,
}

impl LibUi {
    pub(super) fn new(dir: PathBuf, errors: Vec<String>, prefs: LibPrefs) -> Self {
        Self {
            errors,
            dir,
            filter: String::new(),
            cat: String::new(),
            sim_only: false,
            prefs,
            open: false,
            index: None,
            delete: None,
            series_form: None,
            choose: Default::default(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn favorites_and_recent_parts_are_kept_between_runs() {
        let dir = std::env::temp_dir().join(format!("circuitcad_prefs_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut p = LibPrefs::default();
        p.toggle_fav("LM358");
        p.toggle_fav("2N7000");
        p.toggle_fav("LM358");
        for n in ["A", "B", "A"] {
            p.touch(n);
        }
        for i in 0..20 {
            p.touch(&format!("P{i}"));
        }
        assert_eq!(p.fav, vec!["2N7000"]);
        assert_eq!(p.recent.len(), RECENT_MAX);
        p.save(&dir);
        let q = LibPrefs::load(&dir);
        assert_eq!((q.fav, q.recent[0].as_str()), (vec!["2N7000".to_string()], "P19"));
        assert!(LibPrefs::load(&dir.join("none")).fav.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
