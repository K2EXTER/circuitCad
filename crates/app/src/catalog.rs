//! The screen catalog for development (`--catalog`): a list of ready-made screens (a file and the command-line options that open a
//! window or run an analysis), each one a click away, and egui's own style and debug switches. Like Storybook for a web app: to look
//! at one window with real data while changing its code (with hot reloading, `docs/code-notes/app/dev-catalog.md`), or to compare it
//! with a picture made in Figma.
//!
//! The list is `docs/ui-catalog.tsv`, read when the window opens and again with "再読込" (no rebuild to add a screen). A click starts a
//! fresh `App` (as a launch would) and applies that entry's options with the same code as the command line (`args::apply_args`).

use eframe::egui;

/// One screen of the catalog: a line of `docs/ui-catalog.tsv`.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    /// The group in the list ("回路図", "基板" ...).
    pub group: String,
    pub name: String,
    pub note: String,
    /// The command-line options, the file first (paths are from the repository's root).
    pub args: Vec<String>,
}

#[derive(Default)]
pub struct Catalog {
    pub open: bool,
    entries: Vec<Entry>,
    /// The line of the table that could not be read, or the file that is missing.
    error: Option<String>,
    filter: String,
    /// The entry last opened (shown in the list, and "もう一度" opens it again after a code change).
    current: Option<usize>,
    style_open: bool,
    /// The screen to open on the next frame, by name (`--catalog NAME`: a screenshot through the same path as a click).
    pub pending: Option<String>,
    /// The file chosen with "SVG" (the app writes the window there at the end of the frame).
    pub svg_request: Option<std::path::PathBuf>,
}

/// The repository's root: where `docs/ui-catalog.tsv` and the examples are (a build is run from the repository; the working folder is
/// tried first so a copied exe started there finds them too).
fn root() -> std::path::PathBuf {
    let cwd = std::env::current_dir().unwrap_or_default();
    if cwd.join("docs/ui-catalog.tsv").exists() {
        return cwd;
    }
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Reads the table: `group<TAB>name<TAB>note<TAB>options` (the options may be left out). `#` starts a comment line; options are split at spaces and a word with `/`
/// that names a file under the root becomes that file's full path.
pub fn parse(text: &str, root: &std::path::Path) -> Result<Vec<Entry>, String> {
    let mut out = vec![];
    for (n, line) in text.lines().enumerate() {
        let line = line.trim_end_matches('\r');
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        let cols: Vec<&str> = line.split('\t').collect();
        if !(3..=4).contains(&cols.len()) {
            return Err(format!("ui-catalog.tsv の {} 行目: タブで区切った 4 列 (グループ・名前・説明・引数。引数は無くてよい) が要ります ({} 列でした)", n + 1, cols.len()));
        }
        let args = cols
            .get(3)
            .unwrap_or(&"")
            .split_whitespace()
            .map(|w| {
                let p = root.join(w);
                if w.contains('/') && p.exists() { p.to_string_lossy().into_owned() } else { w.to_string() }
            })
            .collect();
        out.push(Entry { group: cols[0].into(), name: cols[1].into(), note: cols[2].into(), args });
    }
    Ok(out)
}

impl Catalog {
    pub fn reload(&mut self) {
        let root = root();
        let file = root.join("docs/ui-catalog.tsv");
        match std::fs::read_to_string(&file) {
            Ok(text) => match parse(&text, &root) {
                Ok(e) => (self.entries, self.error) = (e, None),
                Err(e) => self.error = Some(e),
            },
            Err(e) => self.error = Some(format!("{} を読めません: {e}", file.display())),
        }
    }

    /// The window. Returns the options of the screen to open (the caller starts a fresh app with them).
    pub fn show(&mut self, ctx: &egui::Context) -> Option<Vec<String>> {
        if !self.open {
            return None;
        }
        let mut pick = self.pending.take().and_then(|n| self.entries.iter().position(|e| e.name == n));
        let mut open = self.open;
        egui::Window::new(i18n::tr("画面カタログ (開発用)")).open(&mut open).default_pos([ctx.content_rect().right() - 340.0, 80.0]).default_width(320.0).show(ctx, |ui| crate::widgets::window_body(ui, |ui| {
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut self.filter).hint_text(i18n::tr("絞り込み")).desired_width(150.0));
                if ui.button(i18n::tr("再読込")).on_hover_text(i18n::tr("docs/ui-catalog.tsv を読み直します (画面を足すのにビルドは要りません)")).clicked() {
                    self.reload();
                }
                if let Some(i) = self.current
                    && ui.button(i18n::tr("もう一度")).on_hover_text(i18n::tr("いまの画面を最初から開き直します (コードを直したあとに)")).clicked()
                {
                    pick = Some(i);
                }
            });
            ui.horizontal(|ui| {
                // (egui has it in debug builds only)
                #[cfg(debug_assertions)]
                let mut dbg = ctx.debug_on_hover();
                #[cfg(debug_assertions)]
                if ui.checkbox(&mut dbg, i18n::tr("枠を見る")).on_hover_text(i18n::tr("マウスの下のウィジェットの枠・大きさ・作られた場所を出します (egui の debug_on_hover)")).changed() {
                    ctx.set_debug_on_hover(dbg);
                }
                if ui.button("SVG").on_hover_text(i18n::tr("いまの画面を、Figma で部品を動かせる SVG (窓ごとのレイヤー、文字は文字のまま) に書き出します")).clicked() {
                    let name = self.current.and_then(|i| self.entries.get(i)).map_or("画面".to_string(), |e| e.name.clone());
                    self.svg_request = rfd::FileDialog::new().add_filter("SVG", &["svg"]).set_file_name(format!("{name}.svg")).save_file();
                }
                ui.checkbox(&mut self.style_open, "Style").on_hover_text(i18n::tr("egui の色・余白・文字の大きさをその場で変える窓。気に入った値は theme.rs に写します (再起動で戻ります)"));
            });
            if let Some(e) = &self.error {
                ui.colored_label(ui.visuals().error_fg_color, e);
            }
            ui.separator();
            let f = self.filter.to_lowercase();
            egui::ScrollArea::vertical().max_height(480.0).show(ui, |ui| {
                let mut group = "";
                for (i, e) in self.entries.iter().enumerate() {
                    if !f.is_empty() && ![&e.group, &e.name, &e.note].iter().any(|s| s.to_lowercase().contains(&f)) {
                        continue;
                    }
                    if e.group != group {
                        group = &e.group;
                        ui.label(egui::RichText::new(group).strong());
                    }
                    let r = ui.selectable_label(self.current == Some(i), format!("  {}", e.name));
                    if r.on_hover_text(format!("{}\n\n{}", e.note, e.args.join(" "))).clicked() {
                        pick = Some(i);
                    }
                }
            });
        }));
        self.open = open;
        if self.style_open {
            let theme = ctx.theme();
            egui::Window::new(i18n::tr("Style (開発用)")).open(&mut self.style_open).vscroll(true).show(ctx, |ui| ctx.style_ui(ui, theme));
        }
        pick.map(|i| {
            self.current = Some(i);
            self.entries[i].args.clone()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_the_table_and_finds_the_examples() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let text = "# comment\n回路図\tDC\t動作点\tdocs/examples/series_regulator.schjson --dc\n\n";
        let e = parse(text, &root).unwrap();
        assert_eq!(e.len(), 1);
        assert!(std::path::Path::new(&e[0].args[0]).is_absolute() || e[0].args[0].contains("examples"));
        assert_eq!(e[0].args[1], "--dc");
        assert!(parse("a\tb", &root).unwrap_err().contains("1 行目"));
        assert!(parse("a\tb\tc", &root).unwrap()[0].args.is_empty());
    }

    /// Every line of the real table reads, and every file it names is there.
    #[test]
    fn the_catalog_file_is_good() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let text = std::fs::read_to_string(root.join("docs/ui-catalog.tsv")).unwrap();
        let entries = parse(&text, &root).unwrap();
        assert!(entries.len() >= 10);
        for e in &entries {
            for a in &e.args {
                if a.ends_with(".schjson") || a.ends_with(".pcbjson") || a.ends_with(".ccproj") {
                    assert!(std::path::Path::new(a).exists(), "{}: {a} がありません", e.name);
                }
            }
        }
    }
}
