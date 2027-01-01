//! "前の版とくらべる" (J14): the circuit and the board as they are now against an older version of them: the file as it was saved last, a
//! commit of git, or any other file. The changes are listed in words (`sch_core::diff`, `pcb_core::diff`), and marked on the schematic
//! and the board. Nothing is changed by it.

use crate::{project, App, Mode};
use eframe::egui;
use pcb_core::Board;
use sch_core::Schematic;
use std::path::{Path, PathBuf};

/// The colours of the marks: what came, what went, and what changed where it is. (Not red for what went: the copper of the front is red.)
pub const CAME: egui::Color32 = egui::Color32::from_rgb(90, 255, 120);
pub const GONE: egui::Color32 = egui::Color32::from_rgb(235, 90, 255);
pub const CHANGED: egui::Color32 = egui::Color32::from_rgb(255, 210, 60);

/// The same three for words in the window: deeper on a light panel, where the marks' own colours can't be read.
fn word_colors() -> [egui::Color32; 3] {
    if crate::theme::is_light() {
        [egui::Color32::from_rgb(20, 115, 45), egui::Color32::from_rgb(150, 30, 175), egui::Color32::from_rgb(145, 90, 0)]
    } else {
        [CAME, GONE, CHANGED]
    }
}

/// The amounts in a text, as byte ranges, and whether each came (+) or went (−): "+16.2 mm", "−2". Looked for from `from` on.
fn amounts(text: &str, from: usize) -> Vec<(std::ops::Range<usize>, bool)> {
    let mut v = vec![];
    for (k, c) in text.char_indices().filter(|(k, c)| *k >= from && matches!(c, '+' | '−')) {
        let digits = k + c.len_utf8();
        let n = text[digits..].find(|c: char| !c.is_ascii_digit() && c != '.').unwrap_or(text.len() - digits);
        if n > 0 {
            let end = digits + n;
            v.push((k..end + if text[end..].starts_with(" mm") { 3 } else { 0 }, c == '+'));
        }
    }
    v
}

/// A line of the list: its sign in colour, then the words, with what came and went in them in colour too (`amounts_after`: the name
/// the text begins with, when it has amounts).
fn line(ui: &egui::Ui, sign: char, text: &str, amounts_after: Option<&str>) -> egui::text::LayoutJob {
    let [came, gone, changed] = word_colors();
    let font = egui::TextStyle::Button.resolve(ui.style());
    let mut job = egui::text::LayoutJob::default();
    let mut put = |s: &str, color| job.append(s, 0.0, egui::TextFormat::simple(font.clone(), color));
    let (shape, color) = match sign {
        '+' => ("＋ ", came),
        '-' => ("－ ", gone),
        _ => ("～ ", changed),
    };
    put(shape, color);
    // the rest takes the colour of the button
    let plain = egui::Color32::PLACEHOLDER;
    let mut at = 0;
    if let Some(name) = amounts_after {
        for (r, plus) in amounts(text, if text.starts_with(name) { name.len() } else { 0 }) {
            put(&text[at..r.start], plain);
            put(&text[r.clone()], if plus { came } else { gone });
            at = r.end;
        }
    }
    put(&text[at..], plain);
    job
}

/// The places of the changes in three: only in the older version, only in the newer one, and in both (changed where it is).
fn sorted<'a, M: Clone + PartialEq + 'a>(changes: impl Iterator<Item = (&'a Vec<M>, &'a Vec<M>)>) -> (Vec<M>, Vec<M>, Vec<M>) {
    let (mut gone, mut came, mut same) = (vec![], vec![], vec![]);
    for (old, new) in changes {
        gone.extend(old.iter().filter(|m| !new.contains(m)).cloned());
        came.extend(new.iter().filter(|m| !old.contains(m)).cloned());
        same.extend(new.iter().filter(|m| old.contains(m)).cloned());
    }
    (gone, came, same)
}

/// An older version: a file holds the schematic, the board, or both.
pub struct Version {
    pub label: String,
    pub schematic: Option<Schematic>,
    pub board: Option<Board>,
}

/// A commit that changed the file.
#[derive(Clone)]
struct Commit {
    id: String,
    date: String,
    subject: String,
}

#[derive(Default)]
pub struct VersionWindow {
    pub open: bool,
    old: Option<Version>,
    sch: Vec<sch_core::diff::Change>,
    board: Vec<pcb_core::diff::Change>,
    /// What the changes were made for: the editors' revisions. `None`: to be made again.
    made: Option<(u64, u64)>,
    /// Show the changes on the schematic and the board.
    hide_marks: bool,
    /// The commits of the file, when they were asked for.
    commits: Vec<Commit>,
    trouble: Option<String>,
}

/// What a file's text holds; `board_name`: the board of a project of several boards to take (else the one that was open).
pub fn read(text: &str, label: String, board_name: Option<&str>) -> Result<Version, String> {
    let v: serde_json::Value = serde_json::from_str(text).map_err(|e| format!("ファイルの形式が読めません ({e})"))?;
    let mut out = Version { label, schematic: None, board: None };
    if v.get("schematic").is_some() || v.get("designs").is_some() {
        let mut p = project::parse(text)?;
        let other = board_name.and_then(|n| p.system.names.iter().position(|x| x == n)).and_then(|k| p.system.parked.get_mut(k)?.take());
        let (s, b) = other.map_or((p.schematic, p.board), |d| (d.schematic, d.board));
        (out.schematic, out.board) = (Some(s), Some(b));
    } else if v.get("components").is_some() {
        out.schematic = Some(serde_json::from_value(v).map_err(|e| format!("回路図の部分が読めません ({e})"))?);
    } else if v.get("outline").is_some() {
        out.board = Some(serde_json::from_value(v).map_err(|e| format!("基板の部分が読めません ({e})"))?);
    } else {
        return Err("circuitCad の回路図 (.schjson)・基板 (.pcbjson)・プロジェクト (.ccproj) ではないようです".into());
    }
    if let Some(b) = &mut out.board {
        b.migrate_finish_exclude();
    }
    Ok(out)
}

/// Runs git in the folder of `file`, with its name as the last argument; the error in words.
fn git(file: &Path, args: &[&str]) -> Result<String, String> {
    let (Some(dir), Some(name)) = (file.parent(), file.file_name()) else { return Err("ファイルの場所が分かりません".into()) };
    let dir = if dir.as_os_str().is_empty() { Path::new(".") } else { dir };
    let mut c = std::process::Command::new("git");
    c.args(["-c", "core.fsmonitor=false", "-c", "core.quotepath=false"]).current_dir(dir);
    for a in args {
        c.arg(a.replace("{file}", &name.to_string_lossy()));
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000); // no console window
    }
    let out = c.output().map_err(|_| "git が見つかりません。git を入れていないときは「ファイル…」で前の版のファイルを選びます".to_string())?;
    if !out.status.success() {
        return Err("git の履歴を読めません。このファイルのフォルダが git で管理されていないようです".into());
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

fn commits(file: &Path) -> Result<Vec<Commit>, String> {
    let text = git(file, &["log", "-n", "40", "--date=format:%Y-%m-%d %H:%M", "--format=%h%x09%ad%x09%s", "--", "{file}"])?;
    let list: Vec<Commit> = text
        .lines()
        .filter_map(|l| {
            let mut f = l.splitn(3, '\t').map(str::to_string);
            Some(Commit { id: f.next()?, date: f.next()?, subject: f.next().unwrap_or_default() })
        })
        .collect();
    if list.is_empty() { Err("このファイルは、まだ git にコミットされていません".into()) } else { Ok(list) }
}

impl App {
    /// The files of what is in the editors: the project, or the schematic's and the board's.
    fn version_files(&self) -> Vec<PathBuf> {
        match &self.project {
            Some(p) => vec![p.clone()],
            None => self.sch.path.iter().chain(self.board_ed.path.iter()).cloned().collect(),
        }
    }

    fn board_name(&self) -> Option<String> {
        self.system.names.get(self.system.active).cloned()
    }

    /// Takes the texts of a version (a schematic and a board may be in two files) and compares.
    fn compare_texts(&mut self, texts: Vec<Result<String, String>>, label: String) {
        let name = self.board_name();
        let mut all = Version { label, schematic: None, board: None };
        for t in texts {
            match t.and_then(|t| read(&t, String::new(), name.as_deref())) {
                Ok(v) => (all.schematic, all.board) = (all.schematic.or(v.schematic), all.board.or(v.board)),
                Err(e) => {
                    self.versions.trouble = Some(e);
                    return;
                }
            }
        }
        if all.schematic.is_none() && all.board.is_none() {
            return;
        }
        (self.versions.old, self.versions.made, self.versions.trouble) = (Some(all), None, None);
    }

    /// Compares with a file (the menu, `--compare`).
    pub(crate) fn compare_with_file(&mut self, p: &Path) {
        self.versions.open = true;
        let text = std::fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()));
        self.compare_texts(vec![text], p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default());
    }

    fn compare_with_saved(&mut self) {
        let texts = self.version_files().iter().map(|p| std::fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()))).collect();
        self.compare_texts(texts, i18n::tr("保存してある版").into());
    }

    fn compare_with_commit(&mut self, c: &Commit) {
        let spec = format!("{}:./{{file}}", c.id);
        // (of a schematic and a board in two files, one may not be in that commit yet)
        let mut texts: Vec<_> = self.version_files().iter().map(|p| git(p, &["show", &spec])).collect();
        if texts.iter().any(Result::is_ok) {
            texts.retain(Result::is_ok);
        }
        self.compare_texts(texts, format!("{} {} {}", c.id, c.date, c.subject));
    }

    fn refresh_versions(&mut self, ctx: &egui::Context) {
        // the revisions count the edits when they begin: when a drag or a key ends, look again
        let ended = ctx.input(|i| i.pointer.any_released() || i.events.iter().any(|e| matches!(e, egui::Event::Key { .. } | egui::Event::Text(_))));
        let now = (self.sch.rev, self.board_ed.rev);
        if self.versions.made == Some(now) && !ended {
            return;
        }
        let w = &mut self.versions;
        let Some(old) = &w.old else { return };
        w.sch = old.schematic.as_ref().map_or(vec![], |o| sch_core::diff::diff(o, &self.sch.sch));
        w.board = old.board.as_ref().map_or(vec![], |o| pcb_core::diff::diff(o, &self.board_ed.board));
        w.made = Some(now);
    }

    /// The window, and the marks it puts on the schematic and the board while it is open.
    pub(crate) fn version_window(&mut self, ctx: &egui::Context) {
        (self.sch.version_marks, self.board_ed.version_marks) = (None, None);
        if !self.versions.open {
            return;
        }
        self.refresh_versions(ctx);
        let files = self.version_files();
        let board = self.mode == Mode::Board;
        let (mut open, mut lit, mut go) = (true, None, None);
        let (mut saved, mut pick, mut ask, mut commit, mut to_board) = (false, false, false, None, board);
        let height = (ctx.content_rect().height() - 420.0).clamp(160.0, 560.0);
        let w = &mut self.versions;
        egui::Window::new(i18n::tr("前の版とくらべる")).id(egui::Id::new("version_window")).open(&mut open).default_width(460.0).default_pos([(ctx.content_rect().right() - 500.0).max(320.0), 100.0]).show(ctx, |ui| crate::widgets::window_body(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(i18n::tr("くらべる相手"));
                crate::icons::help(ui, "いまの回路図と基板を、前の版と見くらべます。足した所は緑、消した所は紫、その場で変えた所は黄で、図と基板に重ねて出ます。くらべるだけで、どちらの版も変えません");
            });
            ui.horizontal_wrapped(|ui| {
                let why = files.is_empty().then_some("まだファイルに保存していません");
                saved = crate::widgets::unless(ui, why, egui::Button::new(i18n::tr("保存してある版"))).on_hover_text(i18n::tr("最後に保存したファイルの中身とくらべます。保存する前に、何を変えたかを確かめるときに")).clicked();
                let menu = crate::widgets::unless_ui(ui, why, |ui| {
                    ui.menu_button(i18n::tr("git の版"), |ui| {
                        if w.commits.is_empty() && w.trouble.is_none() {
                            ask = true;
                        }
                        egui::ScrollArea::vertical().max_height(360.0).show(ui, |ui| {
                            for c in &w.commits {
                                let words: String = c.subject.chars().take(40).collect();
                                if ui.button(format!("{}  {words}", c.date)).on_hover_text(format!("{} {}", c.id, c.subject)).clicked() {
                                    commit = Some(c.clone());
                                    ui.close();
                                }
                            }
                        });
                    })
                });
                menu.response.on_hover_text(i18n::tr("このファイルを変えた git のコミットから選びます (新しい順に 40 個)。git を入れていて、フォルダが git で管理されているときに使えます"));
                pick = ui.button(i18n::tr("ファイル…")).on_hover_text(i18n::tr("前の版の回路図 (.schjson)・基板 (.pcbjson)・プロジェクト (.ccproj) を選びます")).clicked();
            });
            if let Some(t) = &w.trouble {
                ui.colored_label(crate::theme::warn(), i18n::tr_dyn(t));
            }
            let Some(old) = &w.old else { return };
            ui.label(egui::RichText::new(i18n::trf!("「{}」からの変更", old.label)).strong());
            let shown = !w.hide_marks;
            let mut show = shown;
            ui.checkbox(&mut show, i18n::tr("図と基板に重ねる (緑: 足した、紫: 消した、黄: 変えた)")).on_hover_text(i18n::tr("外すと、一覧だけになります"));
            w.hide_marks = !show;
            let names = [format!("{} ({})", i18n::tr("回路図"), w.sch.len()), format!("{} ({})", i18n::tr("基板"), w.board.len())];
            for (k, r) in crate::widgets::segment_bar(ui, &[(&names[0], None), (&names[1], None)], Some(board as usize)).into_iter().enumerate() {
                if r.on_hover_text(i18n::tr("一覧と、うしろのタブを切り替えます")).clicked() {
                    to_board = k == 1;
                }
            }
            let (has, count) = if board { (old.board.is_some(), w.board.len()) } else { (old.schematic.is_some(), w.sch.len()) };
            if !has {
                ui.label(i18n::tr(if board { "くらべる相手に、基板が入っていません" } else { "くらべる相手に、回路図が入っていません" }));
                return;
            }
            if count == 0 {
                ui.label(egui::RichText::new(i18n::tr("✔ 違いはありません")).color(crate::theme::ok()));
                return;
            }
            egui::ScrollArea::vertical().id_salt(("version_list", board)).max_height(height).auto_shrink([false, true]).show(ui, |ui| {
                let mut row = |ui: &mut egui::Ui, k: usize, text: egui::text::LayoutJob, place: bool| {
                    let r = ui.add(egui::Button::new(text).frame(false).wrap()).on_hover_text(i18n::tr(if place { "クリックで、その場所へ移ります" } else { "図の上の場所のない変更です" }));
                    if r.hovered() {
                        lit = Some(k);
                    }
                    if r.clicked() {
                        go = Some(k);
                    }
                };
                if board {
                    for (k, c) in w.board.iter().enumerate() {
                        let text = line(ui, c.sign(), &i18n::tr_dyn(&c.text()), c.amounts_after());
                        row(ui, k, text, c.at().is_some());
                    }
                    return;
                }
                for (electrical, title) in [(true, "回路が変わる所"), (false, "描き方と表")] {
                    let of: Vec<_> = w.sch.iter().enumerate().filter(|(_, c)| c.electrical() == electrical).collect();
                    if of.is_empty() {
                        continue;
                    }
                    ui.add_space(crate::theme::SPACE_S);
                    crate::widgets::heading_inline(ui, title);
                    for (k, c) in of {
                        let text = line(ui, c.sign(), &i18n::tr_dyn(&c.text()), None);
                        row(ui, k, text, !c.old.is_empty() || !c.new.is_empty());
                    }
                }
            });
        }));
        self.versions.open = open;
        if open && !self.versions.hide_marks && self.versions.old.is_some() {
            let w = &self.versions;
            let (old, new, same) = sorted(w.sch.iter().map(|c| (&c.old, &c.new)));
            let on = lit.filter(|_| !board).and_then(|k| w.sch.get(k));
            self.sch.version_marks = Some(crate::schematic::VersionMarks { old, new, same, lit: on.map_or(vec![], |c| [&c.old[..], &c.new[..]].concat()) });
            let (old, new, same) = sorted(w.board.iter().map(|c| (&c.old, &c.new)));
            let on = lit.filter(|_| board).and_then(|k| w.board.get(k));
            self.board_ed.version_marks = Some(crate::board_editor::VersionMarks { old, new, same, lit: on.map_or(vec![], |c| [&c.old[..], &c.new[..]].concat()) });
        }
        if let Some(k) = go {
            if board {
                if let Some(p) = self.versions.board.get(k).and_then(|c| c.at()) {
                    self.board_ed.look_at(p);
                }
            } else if let Some(m) = self.versions.sch.get(k).and_then(|c| c.new.first().or(c.old.first()).copied()) {
                self.sch.look_at(m);
            }
        }
        if to_board != board {
            self.mode = if to_board { Mode::Board } else { Mode::Schematic };
        }
        if saved {
            self.compare_with_saved();
        }
        if ask && let Some(f) = files.first() {
            match commits(f) {
                Ok(list) => self.versions.commits = list,
                Err(e) => self.versions.trouble = Some(e),
            }
        }
        if let Some(c) = commit {
            self.compare_with_commit(&c);
        }
        if pick && let Some(p) = rfd::FileDialog::new().add_filter("circuitCad", &["ccproj", "schjson", "pcbjson"]).pick_file() {
            self.compare_with_file(&p);
        }
    }

    /// Opens the window; what it knew of another file is forgotten.
    pub(crate) fn open_versions(&mut self) {
        self.versions = VersionWindow { open: true, ..Default::default() };
        if !self.version_files().is_empty() {
            self.compare_with_saved();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(name: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples").join(name)
    }

    #[test]
    fn the_amounts_in_a_line_are_found_and_the_name_of_a_net_is_not_one() {
        let text = "+5V: 配線 +16.2 mm −17.9 mm、ビア +2 個";
        let found: Vec<_> = amounts(text, "+5V".len()).into_iter().map(|(r, plus)| (&text[r], plus)).collect();
        assert_eq!(found, [("+16.2 mm", true), ("−17.9 mm", false), ("+2", true)]);
    }

    #[test]
    fn a_project_is_compared_with_an_older_one_and_marked() {
        let mut app = App::default();
        let p = project::load(&sample("class_gaps.ccproj")).unwrap();
        (app.sch.sch, app.board_ed.board) = (p.schematic, p.board);
        app.compare_with_file(&sample("class_gaps.ccproj"));
        let ctx = egui::Context::default();
        let frame = |app: &mut App| {
            let mut out = ctx.run_ui(Default::default(), |ui| app.version_window(ui.ctx()));
            out.textures_delta.clear();
        };
        frame(&mut app);
        assert!(app.versions.trouble.is_none() && app.versions.sch.is_empty() && app.versions.board.is_empty(), "{:?} {:?}", app.versions.sch, app.versions.board);
        app.sch.sch.components[2].value = "1k".into();
        app.sch.rev += 1;
        app.board_ed.board.tracks.pop();
        app.board_ed.rev += 1;
        frame(&mut app);
        assert!(app.versions.sch.len() == 1 && app.versions.board.len() == 1);
        assert!(app.sch.version_marks.as_ref().is_some_and(|m| m.same.len() == 1 && m.new.is_empty()) && app.board_ed.version_marks.as_ref().is_some_and(|m| m.old.len() == 1 && m.new.is_empty()));
        // closed: no marks are left
        app.versions.open = false;
        frame(&mut app);
        assert!(app.sch.version_marks.is_none() && app.board_ed.version_marks.is_none());
    }

    /// Through git itself, where the tests run in a clone with git (else there is nothing to ask).
    #[test]
    fn a_commit_of_the_file_is_read() {
        let f = sample("led.schjson");
        let Ok(list) = commits(&f) else { return };
        let text = git(&f, &["show", &format!("{}:./{{file}}", list[0].id)]).unwrap();
        assert!(!list[0].date.is_empty() && read(&text, String::new(), None).unwrap().schematic.is_some());
        assert!(commits(&std::env::temp_dir().join("no_such_file.schjson")).is_err());
    }

    #[test]
    fn a_schematic_alone_and_a_file_of_something_else() {
        let text = std::fs::read_to_string(sample("led.schjson")).unwrap();
        let v = read(&text, "x".into(), None).unwrap();
        assert!(v.schematic.is_some() && v.board.is_none());
        assert!(read("{\"a\": 1}", String::new(), None).is_err() && read("no", String::new(), None).is_err());
    }
}
