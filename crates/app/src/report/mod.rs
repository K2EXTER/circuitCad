//! "設計の報告書" (T5): the drawing, the results of the analyses that have been run, the passes and fails, the parts list, the board and its
//! checks in one HTML file: pictures inside it as SVG, nothing fetched, printed to PDF by the browser. The sections come from the editors
//! (`schematic/report.rs`, `board_editor/report.rs`); this is the document and its window.

use super::*;
use crate::schematic::{BatchItem, RunState};

pub mod chart;

/// One part of the report.
pub struct Section {
    /// Which it is, for the checkboxes ("tran").
    pub key: &'static str,
    pub title: String,
    pub html: String,
    /// The schematic has changed since the result was made.
    pub stale: bool,
    /// What the run was made with ("回路の温度 27 ℃…"); empty when there is nothing to say.
    pub how: String,
    /// The section in a few words for the summary, and whether it passes (None: nothing to judge).
    pub verdict: Option<(Option<bool>, String)>,
    /// What comes near a limit: (what, the part of the limit used, 1 = at it).
    pub tight: Vec<(String, f64)>,
}

/// What a section says, before it has its key and title.
#[derive(Default)]
pub struct Body {
    pub html: String,
    pub verdict: Option<(Option<bool>, String)>,
    pub tight: Vec<(String, f64)>,
}

impl From<String> for Body {
    fn from(html: String) -> Body {
        Body { html, ..Default::default() }
    }
}

impl Body {
    /// Adds the words the summary shows.
    pub fn says(mut self, pass: Option<bool>, words: String) -> Body {
        self.verdict = Some((pass, words));
        self
    }

    /// An analysis that did not come out: the reasons in place of a result.
    pub fn failed(why: &[String]) -> Body {
        let rows: Vec<String> = why.iter().map(|w| escape(&i18n::tr_dyn(w))).collect();
        let head = i18n::tr("計算できませんでした");
        Body::from(format!("<p>{}</p>{}", judged(Some(false), head), list(&rows))).says(Some(false), head.to_string())
    }

    pub fn section(self, key: &'static str, title: &str) -> Section {
        Section { key, title: title.to_string(), html: self.html, stale: false, how: String::new(), verdict: self.verdict, tight: self.tight }
    }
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
.meta{color:#57606a;margin:0 0 14px}.how{color:#57606a;font-size:14px;margin:0 0 8px}.note{white-space:pre-wrap;background:#f6f8fa;padding:10px 14px;border-radius:6px}
nav{font-size:14px;margin:12px 0}nav a{margin-right:14px;color:#1565c0}
table{border-collapse:collapse;margin:8px 0;font-size:14px}th,td{border:1px solid #d0d7de;padding:3px 9px;text-align:left}th{background:#f0f3f6;white-space:nowrap}td{min-width:3.6em}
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
        if !s.how.is_empty() {
            out += &format!("<p class=\"how\">{}</p>", escape(&s.how));
        }
        out += &s.html;
        out += "</section>";
    }
    out += "</body></html>\n";
    out
}

/// From this part of a limit on, the summary names it as close.
const NEAR: f64 = 0.5;

/// The page's first section: what fails, what is old, what is close to its limit, and what was not looked at. It is made of the sections
/// that are in the document; the titles left out by hand (`left_out`) and the analyses never run (`not_run`) are named.
fn summary(sections: &[&Section], left_out: &[&str], not_run: &[&str]) -> Section {
    let judged_ones = || sections.iter().filter(|s| s.verdict.is_some());
    let bad: Vec<&&Section> = judged_ones().filter(|s| !s.stale && s.verdict.as_ref().is_some_and(|v| v.0 == Some(false))).collect();
    let old = sections.iter().filter(|s| s.stale).count();
    let good = judged_ones().filter(|s| !s.stale && s.verdict.as_ref().is_some_and(|v| v.0 == Some(true))).count();
    let head = match (bad.len(), good) {
        (0, 0) => judged(None, i18n::tr("合否を決められる結果は、まだありません")),
        (0, _) => judged(Some(true), &i18n::trf!("確かめた {} 項目に、不合格はありません", good)),
        (n, _) => judged(Some(false), &i18n::trf!("{} 項目に、直す所か確かめる所があります", n)),
    };
    let mut html = format!("<p>{head}</p>");
    if old > 0 {
        html += &format!("<p class=\"stale\">{}</p>", escape(&i18n::trf!("いまの回路図より前の結果が {} 項目あります。合否には数えていません", old)));
    }
    let rows: Vec<Vec<String>> = sections
        .iter()
        .filter_map(|s| {
            let (pass, words) = s.verdict.as_ref()?;
            let text = if s.stale { escape(&i18n::trf!("{} (前の結果)", words)) } else { judged(*pass, words) };
            Some(vec![format!("<a href=\"#{}\">{}</a>", s.key, escape(&s.title)), text])
        })
        .collect();
    if !rows.is_empty() {
        html += &table(&[i18n::tr("項目"), i18n::tr("結果")], &rows);
    }
    let mut tight: Vec<(&Section, &(String, f64))> = sections.iter().filter(|s| !s.stale).flat_map(|s| s.tight.iter().map(move |t| (*s, t))).filter(|(_, t)| t.1.is_finite() && t.1 >= NEAR).collect();
    tight.sort_by(|a, b| b.1 .1.total_cmp(&a.1 .1));
    if !tight.is_empty() {
        let rows: Vec<String> = tight.iter().take(5).map(|(s, (what, used))| format!("{} — {}", escape(&s.title), judged((*used > 1.0).then_some(false), &i18n::trf!("{}: 限りを 100 % として {} %", what, format!("{:.0}", 100.0 * used))))).collect();
        html += &format!("<h3>{}</h3>{}", escape(i18n::tr("余裕の少ない所")), list(&rows));
    }
    if !left_out.is_empty() {
        html += &paragraph(&i18n::trf!("この報告書から外した項目: {}", left_out.join("、")));
    }
    if !not_run.is_empty() {
        html += &format!("<p class=\"how\">{}</p>", escape(&i18n::trf!("まだ回していない解析 (この回路に要らないものも入っています): {}", not_run.join("、"))));
    }
    Body::from(html).section("summary", i18n::tr("まとめ"))
}

/// The date and time here, "2026-12-27 14:05"; in UTC (and saying so) where the system is not asked for the local time.
fn now_text() -> String {
    #[cfg(windows)]
    {
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GetLocalTime(t: *mut [u16; 8]);
        }
        // year, month, day of the week, day, hour, minute, second, millisecond
        let mut t = [0u16; 8];
        // SAFETY: SYSTEMTIME is eight u16 in a row, which is what the call fills
        unsafe { GetLocalTime(&mut t) };
        format!("{:04}-{:02}-{:02} {:02}:{:02}", t[0], t[1], t[3], t[4], t[5])
    }
    #[cfg(not(windows))]
    {
        let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let (y, m, d) = civil(secs / 86400);
        format!("{y:04}-{m:02}-{d:02} {:02}:{:02} UTC", secs / 3600 % 24, secs / 60 % 60)
    }
}

/// The date `days` after 1970-01-01.
#[cfg(any(test, not(windows)))]
fn civil(days: u64) -> (u64, u64, u64) {
    let z = days + 719_468;
    let (era, doe) = (z / 146_097, z % 146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + u64::from(m <= 2), m, doy - (153 * mp + 2) / 5 + 1)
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
    /// The analyses that can be run from here, as of the schematic's revision `rev`, and the ticked ones.
    items: Vec<BatchItem>,
    ticked: std::collections::BTreeSet<&'static str>,
    rev: Option<u64>,
}

impl App {
    /// The sections there is something for, in the order of the document.
    fn report_sections(&mut self) -> Vec<Section> {
        let mut out = self.sch.report_sections();
        // (whether the board still is the schematic's is one of the checks before ordering)
        self.board_ed.note_schematic_diff(&self.sch);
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
        self.look_at_analyses();
        let summary = ("summary", i18n::tr("まとめ").to_string(), false);
        self.report.found = std::iter::once(summary).chain(self.report_sections().iter().map(|s| (s.key, s.title.clone(), s.stale))).collect();
    }

    /// The document with the sections left on.
    pub(crate) fn report_html(&mut self) -> String {
        let all = self.report_sections();
        let (mut used, left): (Vec<&Section>, Vec<&Section>) = all.iter().partition(|s| !self.report.off.contains(s.key));
        let left: Vec<&str> = left.iter().map(|s| s.title.as_str()).collect();
        let first = summary(&used, &left, &self.sch.report_not_run());
        if !self.report.off.contains("summary") {
            used.insert(0, &first);
        }
        let t = &self.sch.sch.title_block;
        let mut meta: Vec<String> = [("版", &t.revision), ("日付", &t.date), ("作者", &t.author), ("メモ", &t.note)].iter().filter(|(_, v)| !v.trim().is_empty()).map(|(k, v)| format!("{}: {}", i18n::tr_dyn(k), v.trim())).collect();
        meta.push(i18n::trf!("書き出し: {}", now_text()));
        meta.push(format!("circuitCad {}", env!("CARGO_PKG_VERSION")));
        html(&self.report_title(), &meta, &self.report.comment, &used)
    }

    pub(crate) fn save_report(&mut self, path: &std::path::Path) -> Result<(), String> {
        std::fs::write(path, self.report_html()).map_err(|e| format!("{}: {e}", path.display()))
    }

    /// Which analyses are missing or old; the quick ones among them are ticked.
    fn look_at_analyses(&mut self) {
        let w = &mut self.report;
        w.rev = Some(self.sch.rev);
        w.items = self.sch.batch_items();
        w.ticked = w.items.iter().filter(|i| i.state == RunState::Old || (i.state == RunState::Missing && !i.heavy)).map(|i| i.key).collect();
    }

    /// Runs what the window would tick by itself (command line `--report-run`).
    pub(crate) fn run_report_analyses(&mut self) {
        self.look_at_analyses();
        self.sch.start_batch(&self.report.ticked);
        self.sch.finish_batch();
    }

    /// "まとめて回す" in the window: the analyses that are missing or old, and how far the queue is.
    fn batch_boxes(&mut self, ui: &mut egui::Ui) {
        if self.sch.batch_busy() {
            ui.horizontal(|ui| {
                ui.spinner();
                let what = self.sch.running().map_or("", |r| i18n::tr(r.what));
                ui.label(i18n::trf!("{} / {}: {}", self.sch.batch.started(), self.sch.batch.total, what));
                if ui.small_button(i18n::tr("止める")).on_hover_text(i18n::tr("いまの解析をやめて、残りも回しません。終わった分の結果は残ります")).clicked() {
                    self.sch.stop_running();
                }
            });
            return;
        }
        let w = &mut self.report;
        let open: Vec<&BatchItem> = w.items.iter().filter(|i| i.state != RunState::Done).collect();
        if open.is_empty() {
            return;
        }
        ui.label(egui::RichText::new(i18n::tr("まだの解析・古い解析")).strong()).on_hover_text(i18n::tr("この回路に合う解析のうち、まだ回していないものと、回路を変える前に回したもの。解析のタブの欄に入っている値 (時間・周波数・負荷など) で回します。測るネットや部品を選ぶ解析 (ノイズ・ばらつきなど) は、一度回したものだけが出ます"));
        for i in open {
            let mut on = w.ticked.contains(i.key);
            ui.horizontal(|ui| {
                if ui.checkbox(&mut on, i.title).changed() {
                    if on { w.ticked.insert(i.key) } else { w.ticked.remove(i.key) };
                }
                if i.state == RunState::Old {
                    ui.label(egui::RichText::new(i18n::tr("古い")).small().color(crate::theme::warn()));
                }
                if i.heavy {
                    ui.label(egui::RichText::new(i18n::tr("時間がかかる")).small().weak()).on_hover_text(i18n::tr("数十秒から数分。はじめは印を外してあります"));
                }
            });
        }
        let why = w.ticked.is_empty().then_some("回す解析を 1 つ以上選んでください");
        if crate::widgets::unless(ui, why, egui::Button::new(i18n::tr("選んだ解析をまとめて回す"))).on_hover_text(i18n::tr("上から順に回します。終わると、下の「入れるもの」に加わります")).clicked() {
            self.sch.start_batch(&w.ticked);
        }
        ui.separator();
    }

    pub(crate) fn report_window(&mut self, ctx: &egui::Context) {
        if self.sch.poll_batch(ctx) && self.report.open {
            self.open_report();
        }
        if !self.report.open {
            return;
        }
        if self.report.rev != Some(self.sch.rev) && !self.sch.batch_busy() {
            self.look_at_analyses();
        }
        let (mut open, mut save, mut again) = (true, false, false);
        let suggested = self.report_title();
        egui::Window::new(i18n::tr("設計の報告書")).open(&mut open).default_pos(crate::widgets::beside_panel()).default_width(380.0).show(ctx, |ui| {
            crate::widgets::window_body(ui, |ui| {
                ui.label(i18n::tr("回路図と、これまでに回した解析の結果を、1 つの HTML にまとめます。")).on_hover_text(i18n::tr("最初に、合否・余裕の少ない所・まだ回していない解析のまとめが付きます。図も中に入っているので、1 つのファイルだけで渡せます。ブラウザで開いて、印刷から PDF にもできます。まだ回していない解析は、下でまとめて回せます"));
                self.batch_boxes(ui);
                let w = &mut self.report;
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
        assert!(h.contains("この報告書から外した項目: 回路図"));
        assert_eq!(file_name("a/b: c"), "a-b- c");
    }

    #[test]
    fn the_summary_counts_no_old_result_and_names_what_is_close() {
        let part = |key, pass, words: &str, used, stale| Section { stale, tight: vec![("U1".into(), used)], ..Body::from("<p></p>".to_string()).says(pass, words.into()).section(key, key) };
        let (good, bad, old) = (part("a", Some(true), "よし", 0.8, false), part("b", Some(false), "だめ", 0.1, false), part("c", Some(false), "前", 0.9, true));
        let s = summary(&[&good, &old], &[], &["AC解析"]).html;
        assert!(s.contains("確かめた 1 項目に、不合格はありません") && s.contains("1 項目あります") && s.contains("80 %") && !s.contains("90 %") && s.contains("AC解析"), "{s}");
        let s = summary(&[&good, &bad], &[], &[]).html;
        assert!(s.contains("1 項目に、直す所") && !s.contains("10 %"), "{s}");
        assert_eq!((civil(0), civil(20_814), civil(19_782)), ((1970, 1, 1), (2026, 12, 27), (2024, 2, 29)));
    }

    #[test]
    fn a_board_brings_its_layers_widths_and_the_checks_before_ordering() {
        let mut app = App::default();
        app.load_project(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples/order_fix.ccproj"));
        let v = app.report_sections();
        let get = |k: &str| v.iter().find(|s| s.key == k).unwrap();
        assert!(get("making").html.contains("0.15 mm"));
        assert_eq!(get("widths").verdict.as_ref().unwrap().0, Some(false));
        assert!(get("order").html.contains("未配線") && get("order").verdict.as_ref().unwrap().0 == Some(false));
    }
}
