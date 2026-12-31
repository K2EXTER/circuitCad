//! "条件から部品を選ぶ": what the part has to stand (volts, amps, a value) goes in, the library's parts that do come out with the numbers
//! that matter, the closest fit first (`part_lib::choose`). Under the conditions, a parts shop's filters: the values of every column with
//! how many parts have them, any number of them picked. A row puts its part on the cursor, a heading sorts.

use super::*;
use part_lib::choose::{by_value, cells, columns, facets, find, narrow, one_per_series, Answer, Facet, Mount, Need, Picked, KINDS};

/// The window's boxes and its last answer.
#[derive(Default)]
pub(super) struct ChooseUi {
    pub open: bool,
    kind: usize,
    /// Per kind: the text of each field, kept while another kind is looked at.
    text: Vec<Vec<String>>,
    pick: Vec<usize>,
    mount: Mount,
    /// The answer and what it was asked with (the kind, the need, the library).
    answer: Option<(Asked, Result<Answer, String>)>,
    /// The values picked in each column of the kind looked at.
    picked: Picked,
    /// Every value of a series, not its best one only.
    all_values: bool,
    /// The column (0: the part's name) the table is sorted by, and whether from large to small; None: by fit.
    sort: Option<(usize, bool)>,
    /// What the table shows of the answer: the filters, the rows' places in it. Made again when any of the above changed.
    view: Option<View>,
}

struct View {
    facets: Vec<Facet>,
    rows: Vec<usize>,
}

/// The three parts of the window stand apart by their ground: the conditions on a raised card, the filters' lists and the table sunken,
/// the table's heading a band.
fn ground(fill: Color32) -> egui::Frame {
    egui::Frame::new().fill(fill).corner_radius(4).inner_margin(egui::Margin::symmetric(8, 6))
}

/// The most rows drawn at a time.
const ROWS: usize = 150;

type Asked = (usize, Need, (u64, usize));

impl ChooseUi {
    fn fill(&mut self) {
        if self.text.len() != KINDS.len() {
            self.text = KINDS.iter().map(|k| k.fields.iter().map(|f| f.example.to_string()).collect()).collect();
            self.pick = vec![0; KINDS.len()];
        }
    }

    /// The numbers typed, or which box does not read.
    fn need(&self) -> Result<Need, String> {
        let k = &KINDS[self.kind];
        let values = k
            .fields
            .iter()
            .zip(&self.text[self.kind])
            .map(|(f, t)| match t.trim() {
                "" => Ok(None),
                t => parse_value(t).map(Some).ok_or_else(|| i18n::trf!("「{}」は数で入れてください (例: 0.5、100u、4.7k)", i18n::tr_dyn(f.label))),
            })
            .collect::<Result<_, _>>()?;
        Ok(Need { values, pick: self.pick[self.kind], mount: self.mount })
    }
}

impl ChooseUi {
    /// The filters and the rows for what is picked now.
    fn look(&mut self) {
        let k = &KINDS[self.kind];
        self.picked.resize(columns(k).len(), Default::default());
        let Some((_, Ok(a))) = &self.answer else { return };
        let kept = narrow(&a.found, &self.picked);
        let kept = if self.all_values { kept } else { one_per_series(kept) };
        let place: std::collections::HashMap<&str, usize> = a.found.iter().enumerate().map(|(i, f)| (f.name.as_str(), i)).collect();
        let mut rows: Vec<usize> = kept.iter().map(|f| place[f.name.as_str()]).collect();
        if let Some((c, down)) = self.sort {
            let text = |i: usize| if c == 0 { a.found[i].name.as_str() } else { cells(&a.found[i])[c - 1] };
            rows.sort_by(|&x, &y| {
                let o = if c == 0 { text(x).cmp(text(y)) } else { by_value(text(x), text(y)) };
                if down { o.reverse() } else { o }
            });
        }
        self.view = Some(View { facets: facets(k, &a.found, &self.picked), rows });
    }

    /// The filter lists side by side; true when a pick changed.
    fn filters(&mut self, ui: &mut egui::Ui) -> bool {
        let Some(view) = &self.view else { return false };
        let on: usize = self.picked.iter().map(|p| p.len()).sum();
        let mut changed = false;
        let title = if on > 0 { i18n::trf!("絞り込み ({} 個を選択中)", on) } else { i18n::tr("絞り込み").to_string() };
        egui::CollapsingHeader::new(title).id_salt("choose_filters").default_open(true).show(ui, |ui| {
            egui::ScrollArea::horizontal().id_salt(("choose_facets", self.kind)).auto_shrink([false, true]).show(ui, |ui| {
                ui.horizontal_top(|ui| {
                    for f in &view.facets {
                        let picked = &mut self.picked[f.column];
                        ui.vertical(|ui| {
                            ui.set_width(146.0);
                            ui.horizontal(|ui| {
                                ui.strong(i18n::tr_dyn(f.title));
                                if !picked.is_empty() && ui.small_button("✕").on_hover_text(i18n::tr("この列で選んだ値を外します")).clicked() {
                                    picked.clear();
                                    changed = true;
                                }
                            });
                            // (a list something is picked in has the accent's edge)
                            let edge = if picked.is_empty() { crate::theme::gray(62) } else { crate::theme::ACCENT_HOVER };
                            ground(ui.visuals().extreme_bg_color).inner_margin(3.0).stroke(egui::Stroke::new(1.0, edge)).show(ui, |ui| {
                                egui::ScrollArea::vertical().id_salt(("choose_facet", self.kind, f.column)).max_height(104.0).min_scrolled_height(104.0).auto_shrink([false, false]).show(ui, |ui| {
                                    ui.spacing_mut().item_spacing.y = 1.0;
                                    ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
                                    for (v, n) in &f.values {
                                        let has = picked.contains(v);
                                        if ui.selectable_label(has, format!("{} ({n})", i18n::tr_dyn(v))).clicked() {
                                            if has { picked.remove(v) } else { picked.insert(v.clone()) };
                                            changed = true;
                                        }
                                    }
                                });
                            });
                        });
                    }
                });
            });
            ui.horizontal(|ui| {
                if on > 0 && ui.small_button(i18n::tr("絞り込みを全部外す")).on_hover_text(i18n::tr("どの列でも選んでいない状態に戻します。上の条件はそのままです")).clicked() {
                    self.picked.iter_mut().for_each(|p| p.clear());
                    changed = true;
                }
                changed |= ui.checkbox(&mut self.all_values, i18n::tr("シリーズの全部の値を出す")).on_hover_text(i18n::tr("外しておくと、同じシリーズからは、いちばん合う値だけを出します")).changed();
                ui.weak(i18n::tr("値をクリックすると、その値の部品だけに。いくつでも選べます。かっこの中は部品の数"));
            });
        });
        changed
    }
}

impl SchEditor {
    /// Opens the window at a kind of part (`part_lib::choose::KINDS` by id; None: where it was).
    pub fn open_choose(&mut self, id: Option<&str>) {
        self.lib.choose.fill();
        self.lib.choose.open = true;
        if let Some(k) = id.and_then(|id| KINDS.iter().position(|k| k.id == id)) {
            self.lib.choose.kind = k;
        }
    }

    pub fn choose_window(&mut self, ctx: &egui::Context) {
        if !self.lib.choose.open {
            return;
        }
        let mut c = std::mem::take(&mut self.lib.choose);
        c.fill();
        let mut open = true;
        let mut chosen = None;
        egui::Window::new(i18n::tr("条件から部品を選ぶ")).open(&mut open).default_pos(crate::widgets::beside_panel()).default_size([900.0, 760.0]).show(ctx, |ui| crate::widgets::window_body(ui, |ui| {
            chosen = self.choose_body(ui, &mut c);
        }));
        c.open = open;
        self.lib.choose = c;
        if let Some(i) = chosen {
            self.choose_library_part(i);
            // its card, with the other values of its series, is under the list
            self.lib.open = true;
            self.basic_open = false;
            self.status = i18n::trf!("{} を置く部品にしました。回路図をクリックして置きます (Esc でやめる)", self.library[i].name);
        }
    }

    /// The boxes and the table; the library part whose row was clicked.
    fn choose_body(&self, ui: &mut egui::Ui, c: &mut ChooseUi) -> Option<usize> {
        ui.horizontal(|ui| {
            ui.label(i18n::tr("選ぶ部品"));
            egui::ComboBox::from_id_salt("choose_kind").width(220.0).height(360.0).selected_text(i18n::tr_dyn(KINDS[c.kind].name)).show_ui(ui, |ui| {
                for (n, k) in KINDS.iter().enumerate() {
                    ui.selectable_value(&mut c.kind, n, i18n::tr_dyn(k.name)).on_hover_text(i18n::tr_dyn(k.about));
                }
            }).response.on_hover_text(i18n::tr("何を選ぶか。種類ごとに、入れる条件が変わります"));
            let bar = crate::widgets::segment_bar(ui, &[("どれでも", None), ("面実装", None), ("足つき", None)], Some(c.mount as usize));
            for (r, (m, tip)) in bar.into_iter().zip([(Mount::Any, "付け方を選びません"), (Mount::Smd, "基板の表面にはんだ付けする、小さな部品だけ"), (Mount::Leaded, "穴に足を通す部品だけ。ブレッドボードや手はんだに")]) {
                if r.on_hover_text(i18n::tr_dyn(tip)).clicked() {
                    c.mount = m;
                }
            }
        });
        if c.answer.as_ref().is_some_and(|(a, _)| a.0 != c.kind) {
            // the columns are another kind's
            (c.picked, c.sort) = (vec![], None);
        }
        let k = &KINDS[c.kind];
        ui.add(egui::Label::new(egui::RichText::new(i18n::tr_dyn(k.about)).weak()).wrap());
        ui.add_space(crate::theme::SPACE_S);
        ground(crate::theme::gray(43)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            // (the empty rings of the choices are the card's own gray: darker here, with an edge)
            let dark = ui.visuals().extreme_bg_color;
            let w = &mut ui.visuals_mut().widgets.inactive;
            (w.bg_fill, w.bg_stroke) = (dark, egui::Stroke::new(1.0, crate::theme::gray(95)));
            egui::Grid::new(("choose_in", c.kind)).num_columns(3).spacing([10.0, 6.0]).show(ui, |ui| {
                for (f, t) in k.fields.iter().zip(&mut c.text[c.kind]) {
                    ui.label(i18n::tr_dyn(f.label)).on_hover_text(i18n::tr_dyn(f.tip));
                    let hint = if f.optional { i18n::tr("空けてもよい") } else { i18n::tr("空けると全部") };
                    ui.add_sized([120.0, 22.0], egui::TextEdit::singleline(t).hint_text(hint)).on_hover_text(i18n::tr_dyn(f.tip));
                    ui.label(i18n::tr_dyn(f.unit));
                    ui.end_row();
                }
            });
            if !k.picks.is_empty() {
                ui.horizontal_wrapped(|ui| {
                    for (n, p) in k.picks.iter().enumerate() {
                        ui.radio_value(&mut c.pick[c.kind], n, i18n::tr_dyn(p));
                    }
                });
            }
        });
        ui.add_space(crate::theme::SPACE_S);
        // the library is gone through again only when something asked changed (it holds tens of thousands of parts)
        let need = match c.need() {
            Ok(n) => n,
            Err(e) => {
                ui.colored_label(crate::theme::error(), e);
                return None;
            }
        };
        let asked = (c.kind, need, (self.lib_rev, self.library.len()));
        if c.answer.as_ref().is_none_or(|(a, _)| *a != asked) {
            let a = find(k, &asked.1, &self.library);
            c.answer = Some((asked, a));
            c.view = None;
        }
        if let Some((_, Err(e))) = &c.answer {
            ui.colored_label(crate::theme::error(), i18n::tr_dyn(e));
            return None;
        }
        if c.view.is_none() {
            c.look();
        }
        if c.filters(ui) {
            c.look();
        }
        let (Some((_, Ok(answer))), Some(view)) = (&c.answer, &c.view) else { return None };
        ui.add_space(crate::theme::SPACE_S);
        if view.rows.is_empty() {
            ui.label(i18n::tr("条件に合う部品がライブラリにありません。値を少しゆるめるか、付け方・種類・絞り込みを外してみてください"));
        } else {
            ui.horizontal(|ui| {
                ui.strong(i18n::trf!("{} 個", view.rows.len()));
                let order = if c.sort.is_some() { i18n::tr("見出しの順。もう一度押すと逆、3 回目で合う順に戻ります") } else { i18n::tr("ちょうどよいものから順に。見出しで並べ替え") };
                ui.weak(format!("{order}。{}", i18n::tr("行をクリックすると、置く部品になります")));
            });
        }
        let (mut chosen, mut sort) = (None, c.sort);
        ground(ui.visuals().extreme_bg_color).show(ui, |ui| egui::ScrollArea::both().id_salt("choose_table").auto_shrink([false, false]).max_height((ui.available_height() - 40.0).max(120.0)).show(ui, |ui| {
            let heads = columns(k);
            // the heading a band, every other row a little lighter, the part on the cursor in the selection's colour
            let placed = self.place_lib.filter(|_| self.tool == Tool::Place).and_then(|i| self.library.get(i)).and_then(|d| view.rows.iter().take(ROWS).position(|&i| answer.found[i].name == d.name));
            let color = move |row: usize, _: &egui::Style| match row {
                0 => Some(crate::theme::gray(64)),
                n if placed == Some(n - 1) => Some(crate::theme::SELECTED_BG),
                n => (n % 2 == 0).then(|| crate::theme::gray(29)),
            };
            egui::Grid::new(("choose_out", c.kind)).num_columns(heads.len() + 2).with_row_color(color).spacing([16.0, 5.0]).show(ui, |ui| {
                if !view.rows.is_empty() {
                    for (n, h) in ["部品"].into_iter().chain(heads).enumerate() {
                        let mark = match c.sort {
                            Some((s, down)) if s == n => if down { " ▼" } else { " ▲" },
                            _ => "",
                        };
                        if ui.add(egui::Button::new(egui::RichText::new(format!("{}{mark}", i18n::tr_dyn(h))).strong()).frame(false)).on_hover_text(i18n::tr("この列で並べ替えます")).clicked() {
                            sort = match c.sort {
                                Some((s, false)) if s == n => Some((n, true)),
                                Some((s, true)) if s == n => None,
                                _ => Some((n, false)),
                            };
                        }
                    }
                    ui.label("");
                    ui.end_row();
                }
                for f in view.rows.iter().take(ROWS).map(|&i| &answer.found[i]) {
                    let part = self.library.iter().position(|d| d.name == f.name);
                    let placing = self.tool == Tool::Place && part.is_some() && self.place_lib == part;
                    // (the mark is at the name too: the caution itself is in the last column, which may be out of sight)
                    let name = if f.caution.is_some() { format!("⚠ {}", f.name) } else { f.name.clone() };
                    let r = ui.selectable_label(placing, egui::RichText::new(name).color(ui.visuals().strong_text_color())).on_hover_ui(|ui| {
                        if let Some(w) = &f.caution {
                            ui.colored_label(crate::theme::warn(), format!("⚠ {}", i18n::tr_dyn(w)));
                        }
                        if let Some(d) = part.and_then(|i| self.library.get(i)) {
                            ui.set_max_width(420.0);
                            ui.label(i18n::tr_text(&d.description));
                        }
                    });
                    if r.clicked() {
                        chosen = part;
                    }
                    for t in cells(f) {
                        ui.label(i18n::tr_dyn(t));
                    }
                    match &f.caution {
                        Some(w) => ui.colored_label(crate::theme::warn(), format!("⚠ {}", i18n::tr_dyn(w))),
                        None => ui.label(""),
                    };
                    ui.end_row();
                }
            });
            if view.rows.len() > ROWS {
                ui.weak(i18n::trf!("ほか {} 個。条件か絞り込みで減らすと出ます", view.rows.len() - ROWS));
            }
        }));
        let mut foot = i18n::tr("最後はデータシートで確かめます").to_string();
        if answer.unknown > 0 {
            foot = format!("{}{foot}", i18n::trf!("値が分からず外した部品: {} 個。", answer.unknown));
        }
        ui.small(foot);
        if sort != c.sort {
            c.sort = sort;
            c.look();
        }
        chosen
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every kind draws its table from its example; a row's part goes on the cursor; a word in a number's box is said.
    #[test]
    fn the_window_lists_parts_and_a_row_is_placed() {
        let mut e = SchEditor::default();
        let ctx = egui::Context::default();
        for k in KINDS {
            e.open_choose(Some(k.id));
            ctx.run_ui(Default::default(), |ui| e.choose_window(ui.ctx())).textures_delta.clear();
            let (_, a) = e.lib.choose.answer.as_ref().unwrap();
            assert!(a.as_ref().is_ok_and(|a| !a.found.is_empty()), "{}: {a:?}", k.id);
        }
        // the filters narrow, a heading sorts, and the boxes left empty ask for everything
        let c = &mut e.lib.choose;
        c.kind = KINDS.iter().position(|k| k.id == "fuse").unwrap();
        c.text[c.kind].iter_mut().for_each(String::clear);
        c.all_values = true;
        let show = |e: &mut SchEditor| {
            ctx.run_ui(Default::default(), |ui| e.choose_window(ui.ctx())).textures_delta.clear();
            let c = &e.lib.choose;
            let found = &c.answer.as_ref().unwrap().1.as_ref().unwrap().found;
            c.view.as_ref().unwrap().rows.iter().map(|&i| found[i].name.clone()).collect::<Vec<_>>()
        };
        assert_eq!(show(&mut e).len(), 71);
        let k = &KINDS[e.lib.choose.kind];
        let col = columns(k).iter().position(|c| *c == "速さ").unwrap();
        e.lib.choose.picked[col].insert("速断形".into());
        e.lib.choose.sort = Some((columns(k).iter().position(|c| *c == "定格・保持電流").unwrap() + 1, true));
        e.lib.choose.look();
        let names = show(&mut e);
        assert_eq!((names.len(), names[0].as_str()), (25, "5SF10-R"), "the fast ones, the largest first");
        // another kind has its own columns: nothing stays picked
        e.open_choose(Some("mosfet"));
        assert!(!show(&mut e).is_empty() && e.lib.choose.picked.iter().all(|p| p.is_empty()) && e.lib.choose.sort.is_none());
        e.lib.choose.text[e.lib.choose.kind][1] = "たくさん".into();
        assert!(e.lib.choose.need().unwrap_err().contains("流す電流"));
    }
}
