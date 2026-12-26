//! "設計の報告書" (T5): the drawing, the results of the analyses that have been run, the passes and fails, the parts list, the board and its
//! checks in one HTML file: pictures inside it as SVG, nothing fetched, printed to PDF by the browser. The sections come from the editors
//! (`schematic/report.rs`, `board_editor/report.rs`); this is the document and its window.

use super::*;

pub mod chart;

/// One part of the report.
pub struct Section {
    /// Which it is, for the checkboxes ("tran").
    pub key: &'static str,
    pub title: String,
    pub html: String,
    /// The schematic has changed since the result was made.
    pub stale: bool,
}

pub fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// A table; the cells are HTML already (`escape`).
pub fn table(head: &[&str], rows: &[Vec<String>]) -> String {
    let h: String = head.iter().map(|h| format!("<th>{}</th>", escape(h))).collect();
    let r: String = rows.iter().map(|r| format!("<tr>{}</tr>", r.iter().map(|c| format!("<td>{c}</td>")).collect::<String>())).collect();
    format!("<table><tr>{h}</tr>{r}</table>")
}

/// "✓ text" in green, "× text" in red, or as it is.
pub fn judged(pass: Option<bool>, text: &str) -> String {
    match pass {
        Some(true) => format!("<span class=\"ok\">✓ {}</span>", escape(text)),
        Some(false) => format!("<span class=\"bad\">× {}</span>", escape(text)),
        None => escape(text),
    }
}

pub fn paragraph(s: &str) -> String {
    format!("<p>{}</p>", escape(s))
}

pub fn list(items: &[String]) -> String {
    format!("<ul>{}</ul>", items.iter().map(|i| format!("<li>{i}</li>")).collect::<String>())
}

const CSS: &str = "body{font-family:'BIZ UDPGothic','Yu Gothic UI','Meiryo','Hiragino Sans','Noto Sans CJK JP',sans-serif;color:#1b1f23;max-width:960px;margin:24px auto;padding:0 16px;line-height:1.6}
h1{font-size:26px;margin:0 0 4px}h2{font-size:19px;border-bottom:2px solid #1565c0;padding-bottom:3px;margin:34px 0 10px}h3{font-size:15px;margin:18px 0 6px}
.meta{color:#57606a;margin:0 0 14px}.note{white-space:pre-wrap;background:#f6f8fa;padding:10px 14px;border-radius:6px}
nav{font-size:14px;margin:12px 0}nav a{margin-right:14px;color:#1565c0}
table{border-collapse:collapse;margin:8px 0;font-size:14px}th,td{border:1px solid #d0d7de;padding:3px 9px;text-align:left}th{background:#f0f3f6}
figure{margin:10px 0;break-inside:avoid}figure svg{max-width:100%;height:auto}figcaption{font-size:13px;color:#333}
#board svg{width:440px}.chart{width:100%}.chart text{font-size:11px;fill:#444}.chart .grid{stroke:#e3e6e9;fill:none}.chart .frame{fill:none;stroke:#8c959f}.chart polyline{fill:none;stroke-width:1.4;stroke-linejoin:round}
.ok{color:#1a7f37}.bad{color:#cf222e;font-weight:bold}.stale{color:#9a6700;background:#fff8c5;padding:4px 10px;border-radius:4px;font-size:14px}
@media print{body{margin:0;max-width:none}nav{display:none}h2{break-after:avoid}table{break-inside:auto}tr{break-inside:avoid}}";

/// The whole document.
pub fn html(title: &str, meta: &[String], comment: &str, sections: &[&Section]) -> String {
    let lang = if i18n::is_ja() { "ja" } else { "en" };
    let nav: String = sections.iter().map(|s| format!("<a href=\"#{}\">{}</a>", s.key, escape(&s.title))).collect();
    let mut out = format!("<!DOCTYPE html>\n<html lang=\"{lang}\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width\"><title>{0}</title><style>{CSS}</style></head><body><h1>{0}</h1>", escape(title));
    if !meta.is_empty() {
        out += &format!("<p class=\"meta\">{}</p>", meta.iter().map(|m| escape(m)).collect::<Vec<_>>().join("　"));
    }
    if !comment.trim().is_empty() {
        out += &format!("<div class=\"note\">{}</div>", escape(comment.trim()));
    }
    out += &format!("<nav>{nav}</nav>");
    for s in sections {
        out += &format!("<section id=\"{}\"><h2>{}</h2>", s.key, escape(&s.title));
        if s.stale {
            out += &format!("<p class=\"stale\">{}</p>", escape(i18n::tr("この結果は、いまの回路図より前のものです")));
        }
        out += &s.html;
        out += "</section>";
    }
    out += "</body></html>\n";
    out
}

/// The window's state.
#[derive(Default)]
pub struct ReportWindow {
    pub open: bool,
    title: String,
    comment: String,
    /// The sections taken out, by key.
    off: std::collections::BTreeSet<&'static str>,
    /// What could be put in when the window was opened (made again by "見直す").
    found: Vec<(&'static str, String, bool)>,
    message: Option<Result<String, String>>,
}

impl App {
    /// The sections there is something for, in the order of the document.
    fn report_sections(&mut self) -> Vec<Section> {
        let mut out = self.sch.report_sections();
        out.extend(self.board_ed.report_sections());
        out
    }

    fn report_title(&self) -> String {
        let named = |p: &Option<std::path::PathBuf>| p.as_ref().and_then(|p| p.file_stem()).map(|s| s.to_string_lossy().into_owned());
        [self.report.title.trim(), self.sch.sch.title_block.title.trim()].into_iter().find(|t| !t.is_empty()).map(str::to_string).or_else(|| named(&self.project)).or_else(|| named(&self.sch.path)).unwrap_or_else(|| i18n::tr("設計の報告書").to_string())
    }

    pub(crate) fn open_report(&mut self) {
        self.report.open = true;
        self.report.message = None;
        self.report.found = self.report_sections().iter().map(|s| (s.key, s.title.clone(), s.stale)).collect();
    }

    /// The document with the sections left on.
    pub(crate) fn report_html(&mut self) -> String {
        let all = self.report_sections();
        let used: Vec<&Section> = all.iter().filter(|s| !self.report.off.contains(s.key)).collect();
        let t = &self.sch.sch.title_block;
        let meta: Vec<String> = [("版", &t.revision), ("日付", &t.date), ("作者", &t.author), ("メモ", &t.note)].iter().filter(|(_, v)| !v.trim().is_empty()).map(|(k, v)| format!("{}: {}", i18n::tr_dyn(k), v.trim())).collect();
        html(&self.report_title(), &meta, &self.report.comment, &used)
    }

    pub(crate) fn save_report(&mut self, path: &std::path::Path) -> Result<(), String> {
        std::fs::write(path, self.report_html()).map_err(|e| format!("{}: {e}", path.display()))
    }

    pub(crate) fn report_window(&mut self, ctx: &egui::Context) {
        if !self.report.open {
            return;
        }
        let (mut open, mut save, mut again) = (true, false, false);
        let suggested = self.report_title();
        let w = &mut self.report;
        egui::Window::new(i18n::tr("設計の報告書")).open(&mut open).default_pos(crate::widgets::beside_panel()).default_width(380.0).show(ctx, |ui| {
            crate::widgets::window_body(ui, |ui| {
                ui.label(i18n::tr("回路図と、これまでに回した解析の結果を、1 つの HTML にまとめます。")).on_hover_text(i18n::tr("図も中に入っているので、1 つのファイルだけで渡せます。ブラウザで開いて、印刷から PDF にもできます。まだ回していない解析は入りません。先に回してから書き出してください"));
                egui::Grid::new("report_grid").num_columns(2).show(ui, |ui| {
                    ui.label(i18n::tr("題名"));
                    ui.add(egui::TextEdit::singleline(&mut w.title).desired_width(260.0).hint_text(suggested)).on_hover_text(i18n::tr("空なら、図枠のタイトルかファイルの名前になります。版・日付・作者は「図枠」のものが入ります"));
                    ui.end_row();
                    ui.label(i18n::tr("ひとこと"));
                    ui.add(egui::TextEdit::multiline(&mut w.comment).desired_rows(3).desired_width(260.0)).on_hover_text(i18n::tr("題名の下に入る文。何を作ったか、分かったこと、残っていること"));
                    ui.end_row();
                });
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new(i18n::tr("入れるもの")).strong());
                    again = ui.small_button(i18n::tr("見直す")).on_hover_text(i18n::tr("窓を開いたあとに回した解析も、一覧に入れます")).clicked();
                });
                for (key, title, stale) in &w.found {
                    let mut on = !w.off.contains(key);
                    ui.horizontal(|ui| {
                        if ui.checkbox(&mut on, title).changed() {
                            if on { w.off.remove(key) } else { w.off.insert(key) };
                        }
                        if *stale {
                            ui.label(egui::RichText::new(i18n::tr("古い結果")).small().color(crate::theme::warn())).on_hover_text(i18n::tr("この結果のあとで回路図が変わりました。もう一度回すと新しくなります。このまま書き出すと、古いことを書き添えます"));
                        }
                    });
                }
                let why = (w.found.iter().all(|(k, ..)| w.off.contains(k))).then_some("入れるものを 1 つ以上選んでください");
                save = crate::widgets::primary_button(ui, why, "HTML で保存…").on_hover_text(i18n::tr("保存する場所を選びます。保存したら、ブラウザで開きます")).clicked();
                match &w.message {
                    Some(Ok(m)) => {
                        ui.label(egui::RichText::new(m).small().color(crate::theme::ok()));
                    }
                    Some(Err(e)) => {
                        ui.colored_label(crate::theme::error(), e);
                    }
                    None => {}
                }
            });
        });
        self.report.open = open;
        if again {
            self.open_report();
        }
        if save && let Some(p) = rfd::FileDialog::new().add_filter("HTML", &["html"]).set_file_name(format!("{}.html", file_name(&self.report_title()))).save_file() {
            self.report.message = Some(match self.save_report(&p) {
                Ok(()) => {
                    ctx.open_url(egui::OpenUrl::new_tab(format!("file:///{}", p.display().to_string().replace('\\', "/").replace(' ', "%20"))));
                    Ok(i18n::trf!("保存しました: {}", p.display()))
                }
                Err(e) => Err(i18n::trf!("保存できませんでした: {e}")),
            });
        }
    }
}

/// `title` as a file's name.
fn file_name(title: &str) -> String {
    title.chars().map(|c| if r#"\/:*?"<>|"#.contains(c) { '-' } else { c }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_report_of_a_sample_holds_what_was_run_and_nothing_else() {
        let mut app = App::default();
        app.sch.load_path(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples/value_fit.schjson"));
        app.sch.sch.title_block.author = "A <b>".into();
        app.sch.analyze_dc();
        app.sch.analyze_tran();
        let h = app.report_html();
        assert!(h.starts_with("<!DOCTYPE html>") && h.contains("id=\"schematic\"") && h.contains("id=\"tran\"") && h.contains("class=\"chart\""));
        assert!(h.contains("A &lt;b&gt;") && !h.contains("id=\"ac\"") && !h.contains("class=\"stale\""));
        // nothing is fetched from anywhere
        assert!(!h.contains("src=") && !h.contains("http://") || h.matches("http://").count() == h.matches("xmlns=\"http://www.w3.org/2000/svg\"").count());
        // the drawing changed: the result says that it is older; a section can be left out
        app.sch.sch.components[1].value = "2k".into();
        app.report.off.insert("schematic");
        let h = app.report_html();
        assert!(h.contains("class=\"stale\"") && !h.contains("id=\"schematic\""));
        assert_eq!(file_name("a/b: c"), "a-b- c");
    }
}
