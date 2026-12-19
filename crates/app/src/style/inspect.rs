//! 「見た目の調査」(F12): the browser's "inspect element" for the style sheet. 「画面から選ぶ」 (or Ctrl+Shift+C) and a click on the
//! screen picks the innermost marked scope there (`dom.rs`); the window shows its chain, where the code marked it, the rules that
//! apply with each value, and changes a value in place in the file (`sheet::set_value`), or adds one (`sheet::add_declaration`). The
//! tab 「画面全体」 edits the tokens (`:root`). A change is written and put in use at once (`save_text`).

use super::sheet::{self, El, Sheet};
use super::{Kind, dom};
use eframe::egui;

#[derive(Default, PartialEq, Clone, Copy)]
enum Tab {
    #[default]
    Picked,
    Tokens,
}

#[derive(Default)]
pub struct Inspector {
    pub open: bool,
    picking: bool,
    tab: Tab,
    /// The chain of the scope picked and where it was marked.
    picked: Option<(Vec<El>, String)>,
    /// The scopes of the last frame (`dom::begin_frame`).
    nodes: Vec<dom::Node>,
    /// The new declaration: which property, on which selector (an index into `selectors`), with what value.
    add_prop: usize,
    add_on: usize,
    add_value: String,
    /// Raw texts being typed (key: the declaration's place), written when the field is left.
    typing: Option<(String, String)>,
    /// `--inspect SELECTOR`: pick the first scope whose chain ends so, once one is drawn.
    pub pick_when_drawn: Option<String>,
    msg: String,
}

/// The scope under `pos`: the smallest marked rectangle there.
fn under(nodes: &[dom::Node], pos: egui::Pos2) -> Option<&dom::Node> {
    nodes.iter().filter(|n| n.rect.contains(pos)).min_by(|a, b| a.rect.area().total_cmp(&b.rect.area()))
}

/// The selectors offered for a new declaration on the chain: the element alone, with its nearest named ancestor, and the whole chain.
fn selectors(chain: &[El]) -> Vec<String> {
    let Some(last) = chain.last() else { return vec![] };
    let mut out = vec![last.text()];
    if let Some(named) = chain[..chain.len() - 1].iter().rev().find(|e| e.name.is_some()) {
        out.push(format!("{} {}", named.text(), last.text()));
    }
    let all = dom::chain_text(chain);
    if !out.contains(&all) {
        out.push(all);
    }
    out
}

impl Inspector {
    /// Every frame, before the panels: F12 and Ctrl+Shift+C, the last frame's scopes, the picking overlay and the window.
    pub fn frame(&mut self, ctx: &egui::Context) -> Option<String> {
        let nodes = dom::begin_frame();
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::F12)) {
            self.open = !self.open;
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::CTRL | egui::Modifiers::SHIFT, egui::Key::C)) {
            self.open = true;
            self.picking = true;
        }
        dom::RECORD.store(self.open, std::sync::atomic::Ordering::Relaxed);
        if !self.open {
            self.picking = false;
            return None;
        }
        // the first frame with the inspector open has no scopes yet: keep the last list until one comes
        if !nodes.is_empty() {
            self.nodes = nodes;
        }
        ctx.request_repaint_after(std::time::Duration::from_millis(200));
        if let Some(want) = self.pick_when_drawn.clone()
            && let Some(n) = self.nodes.iter().find(|n| dom::chain_text(&n.chain).ends_with(&want))
        {
            self.picked = Some((n.chain.clone(), format!("{}:{}", n.at.file(), n.at.line())));
            self.pick_when_drawn = None;
        }
        if self.picking {
            self.pick_overlay(ctx);
        }
        self.window(ctx);
        (!self.msg.is_empty()).then(|| std::mem::take(&mut self.msg))
    }

    fn pick_overlay(&mut self, ctx: &egui::Context) {
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.picking = false;
            return;
        }
        let screen = ctx.content_rect();
        egui::Area::new(egui::Id::new("style_pick")).order(egui::Order::Foreground).fixed_pos(screen.min).show(ctx, |ui| {
            let resp = ui.allocate_response(screen.size(), egui::Sense::click());
            let painter = ui.painter();
            let Some(pos) = resp.hover_pos() else { return };
            if let Some(n) = under(&self.nodes, pos) {
                let accent = super::color("accent", crate::theme::ACCENT);
                painter.rect_filled(n.rect, 2.0, accent.gamma_multiply(0.25));
                painter.rect_stroke(n.rect, 2.0, egui::Stroke::new(2.0, crate::theme::info()), egui::StrokeKind::Outside);
                let label = dom::chain_text(&n.chain);
                let at = egui::pos2(n.rect.left(), (n.rect.top() - 18.0).max(screen.top()));
                let g = painter.layout_no_wrap(label, egui::FontId::proportional(12.0), egui::Color32::WHITE);
                painter.rect_filled(egui::Rect::from_min_size(at, g.size()).expand(3.0), 3.0, egui::Color32::from_black_alpha(220));
                painter.galley(at, g, egui::Color32::WHITE);
                if resp.clicked() {
                    self.picked = Some((n.chain.clone(), format!("{}:{}", n.at.file(), n.at.line())));
                    self.tab = Tab::Picked;
                    self.picking = false;
                    self.add_on = 0;
                }
            }
        });
    }

    fn window(&mut self, ctx: &egui::Context) {
        let mut open = self.open;
        egui::Window::new(i18n::tr("見た目の調査")).open(&mut open).default_width(420.0).default_pos(egui::pos2(ctx.content_rect().right() - 460.0, 60.0)).show(ctx, |ui| {
            let file = super::live_file();
            ui.horizontal(|ui| {
                ui.label(i18n::tr("表"));
                match &file {
                    Some(p) => ui.monospace(p.display().to_string()).on_hover_text(i18n::tr("この表を保存すると、0.5 秒ほどで画面に効きます。ここで値を変えたときも、この表に書き戻します")),
                    None => ui.weak(i18n::tr("exe に組み込んだ表 (値を変えると、アプリのデータのフォルダに ui.css を作って書きます)")),
                };
            });
            let sheet = super::sheet();
            if let Some(e) = sheet.errors.first() {
                ui.colored_label(crate::theme::warn(), i18n::trf!("読めない所: {e}"));
            }
            ui.horizontal(|ui| {
                ui.selectable_value(&mut self.tab, Tab::Picked, i18n::tr("選んだ部品"));
                ui.selectable_value(&mut self.tab, Tab::Tokens, i18n::tr("画面全体 (:root)"));
            });
            ui.separator();
            egui::ScrollArea::vertical().max_height(ctx.content_rect().height() - 200.0).show(ui, |ui| match self.tab {
                Tab::Picked => self.picked_tab(ui, &sheet),
                Tab::Tokens => self.tokens_tab(ui, &sheet),
            });
        });
        self.open = open;
    }

    fn picked_tab(&mut self, ui: &mut egui::Ui, sheet: &Sheet) {
        let label = if self.picking { i18n::tr("画面の部品をクリック… (Esc でやめる)") } else { i18n::tr("画面から選ぶ") };
        if ui.selectable_label(self.picking, label).on_hover_text(i18n::tr("押してから画面の部品をクリックすると、その部品に当てはまる行が出ます (Ctrl+Shift+C でも)。印の付いた範囲と部品が選べます")).clicked() {
            self.picking = !self.picking;
        }
        let Some((chain, at)) = self.picked.clone() else {
            ui.weak(i18n::tr("まだ選んでいません。印の付いたもの: パネル・主な操作のボタン・見出し・折りたたみの区切り・並んだ切り替え・タブ"));
            return;
        };
        egui::Grid::new("style_picked").num_columns(2).spacing([10.0, 4.0]).show(ui, |ui| {
            ui.label(i18n::tr("場所"));
            ui.add(egui::Label::new(egui::RichText::new(dom::chain_text(&chain)).monospace()).wrap());
            ui.end_row();
            ui.label(i18n::tr("コード"));
            ui.horizontal(|ui| {
                ui.monospace(&at);
                if ui.small_button(i18n::tr("写す")).on_hover_text(i18n::tr("ファイルと行をクリップボードに写します (直してほしいとき、この行を添えて頼めます)")).clicked() {
                    ui.ctx().copy_text(at.clone());
                }
            });
            ui.end_row();
        });
        ui.add_space(crate::theme::SPACE_S);
        let rules = sheet.matching(&chain);
        let applied = sheet.applied(&chain);
        if rules.is_empty() {
            ui.weak(i18n::tr("当てはまる行はありません (画面全体の決まりのまま)。下で足せます"));
        }
        // most specific last in the list, so the one in force is at the bottom, as the sheet reads
        for &ri in &rules {
            let r = &sheet.rules[ri];
            ui.horizontal(|ui| {
                ui.strong(&r.selector.text);
                ui.weak(i18n::trf!("{} 行目", r.line));
            });
            ui.indent(("rule", ri), |ui| {
                for (di, d) in r.decls.iter().enumerate() {
                    let in_force = applied.get(&d.prop).is_some_and(|a| a.rule == ri && a.decl == di);
                    self.decl_row(ui, sheet, d, in_force);
                }
            });
        }
        ui.separator();
        self.add_row(ui, sheet, &chain);
    }

    /// One declaration: its name, an editor by its kind, and its text.
    fn decl_row(&mut self, ui: &mut egui::Ui, sheet: &Sheet, d: &sheet::Decl, in_force: bool) {
        ui.horizontal(|ui| {
            let name = egui::RichText::new(&d.prop).monospace();
            let name = if in_force { name } else { name.strikethrough().weak() };
            let tip = super::PROPERTIES.iter().find(|(p, _, _)| *p == d.prop).map_or("", |(_, t, _)| *t);
            ui.label(name).on_hover_text(if in_force { i18n::tr(tip).to_string() } else { i18n::trf!("{tip} (もっと当てはまる行の値が効いています)").to_string() });
            if let Some(new) = edit_value(ui, &d.prop, &d.value) {
                self.write(ui.ctx(), sheet::set_value(&sheet.text, &d.span, &new));
            }
            // the text itself, written when the field is left
            let key = format!("{}:{}", d.line, d.span.start);
            let mut text = match &self.typing {
                Some((k, t)) if *k == key => t.clone(),
                _ => d.value.clone(),
            };
            let resp = ui.add(egui::TextEdit::singleline(&mut text).desired_width(140.0).font(egui::TextStyle::Monospace));
            if resp.changed() {
                self.typing = Some((key.clone(), text.clone()));
            }
            if resp.lost_focus() && self.typing.as_ref().is_some_and(|(k, _)| *k == key) {
                self.typing = None;
                if text != d.value {
                    self.write(ui.ctx(), sheet::set_value(&sheet.text, &d.span, &text));
                }
            }
        });
    }

    fn add_row(&mut self, ui: &mut egui::Ui, sheet: &Sheet, chain: &[El]) {
        let sels = selectors(chain);
        self.add_on = self.add_on.min(sels.len().saturating_sub(1));
        ui.label(i18n::tr("値を足す"));
        ui.horizontal(|ui| {
            egui::ComboBox::from_id_salt("style_add_prop").selected_text(super::PROPERTIES[self.add_prop].0).show_ui(ui, |ui| {
                for (i, (p, tip, _)) in super::PROPERTIES.iter().enumerate() {
                    ui.selectable_value(&mut self.add_prop, i, *p).on_hover_text(i18n::tr(tip));
                }
            });
            egui::ComboBox::from_id_salt("style_add_on").selected_text(sels.get(self.add_on).cloned().unwrap_or_default()).show_ui(ui, |ui| {
                for (i, s) in sels.iter().enumerate() {
                    ui.selectable_value(&mut self.add_on, i, s);
                }
            })
            .response
            .on_hover_text(i18n::tr("どこに効かせるか: この種類とクラスのもの全部、名前の付いた先祖の中だけ、いまの場所そのものだけ"));
        });
        ui.horizontal(|ui| {
            let (prop, _, kind) = super::PROPERTIES[self.add_prop];
            if self.add_value.is_empty() {
                self.add_value = match kind {
                    Kind::Color => "#ffffff".into(),
                    Kind::Number => "4".into(),
                    Kind::Pair => "8 3".into(),
                    Kind::Text => "1 #808080".into(),
                };
            }
            ui.add(egui::TextEdit::singleline(&mut self.add_value).desired_width(140.0).font(egui::TextStyle::Monospace));
            if ui.button(i18n::tr("足す")).on_hover_text(i18n::tr("選んだ場所の行に、この値を足します (その行が無ければ、表の最後に新しい行を作ります)")).clicked()
                && let Some(sel) = sels.get(self.add_on)
            {
                let close = sheet.rules.iter().find(|r| r.selector.text == *sel).map(|r| r.close);
                let text = sheet::add_declaration(&sheet.text, close, sel, prop, self.add_value.trim());
                self.write(ui.ctx(), text);
                self.add_value.clear();
            }
        });
    }

    fn tokens_tab(&mut self, ui: &mut egui::Ui, sheet: &Sheet) {
        ui.weak(i18n::tr("画面全体の決まり。パネルの明るさ (設定 → 表示) によって :root.light か :root.dark の値が上に重なります"));
        let light = crate::theme::is_light();
        let theme = if light { "light" } else { "dark" };
        for r in sheet.rules.iter().filter(|r| r.selector.is_root() && r.selector.parts[0].classes.iter().all(|c| c == theme)) {
            ui.horizontal(|ui| {
                ui.strong(&r.selector.text);
                ui.weak(i18n::trf!("{} 行目", r.line));
            });
            ui.indent(("tokens", r.line), |ui| {
                for d in &r.decls {
                    self.decl_row(ui, sheet, d, true);
                }
            });
        }
    }

    fn write(&mut self, ctx: &egui::Context, text: String) {
        self.msg = match super::save_text(ctx, &text) {
            Ok(p) => format!("見た目の表を書き換えました: {}", p.display()),
            Err(e) => e,
        };
    }
}

/// Why a value through `var(…)` is not dragged.
const NAMED: &str = "トークンの名前 (var) で書いた値です。変えるときは右の欄で書き換えるか、「画面全体」のタブでトークンの値を";

/// The editor for one value: a colour button, a number or two to drag. The new text when it changed.
fn edit_value(ui: &mut egui::Ui, prop: &str, value: &str) -> Option<String> {
    match super::kind_of(prop, value) {
        Kind::Color => {
            let mut c = super::color_of(value)?;
            egui::color_picker::color_edit_button_srgba(ui, &mut c, egui::color_picker::Alpha::OnlyBlend).changed().then(|| sheet::color_text(c))
        }
        Kind::Number => {
            let mut x = *super::numbers_of(value).first()?;
            // a `var(…)` is shown with its value but only changed by typing (dragging would write a number over the name)
            let why = value.trim().starts_with("var(").then_some(NAMED);
            let r = crate::widgets::unless(ui, why, egui::DragValue::new(&mut x).speed(0.25).range(0.0..=400.0));
            r.changed().then(|| sheet::number_text(x))
        }
        Kind::Pair => {
            let n = super::numbers_of(value);
            let (mut a, mut b) = (*n.first()?, *n.get(1).or(n.first())?);
            let why = value.trim().starts_with("var(").then_some(NAMED);
            let ra = crate::widgets::unless(ui, why, egui::DragValue::new(&mut a).speed(0.25).range(0.0..=400.0));
            let rb = crate::widgets::unless(ui, why, egui::DragValue::new(&mut b).speed(0.25).range(0.0..=400.0));
            (ra.changed() || rb.changed()).then(|| format!("{} {}", sheet::number_text(a), sheet::number_text(b)))
        }
        Kind::Text => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_offered_selectors_go_from_the_element_to_the_whole_chain() {
        let chain: Vec<El> = ["window", "panel#schematic", "section", "button.primary"].iter().map(|s| El::parse(s)).collect();
        assert_eq!(selectors(&chain), vec!["button.primary", "panel#schematic button.primary", "window panel#schematic section button.primary"]);
        let r = |x: f32, y: f32, w: f32| egui::Rect::from_min_size(egui::pos2(x, y), egui::vec2(w, w));
        let node = |rect| dom::Node { chain: vec![], rect, at: std::panic::Location::caller() };
        let nodes = [node(r(0.0, 0.0, 100.0)), node(r(10.0, 10.0, 20.0))];
        assert_eq!(under(&nodes, egui::pos2(15.0, 15.0)).map(|n| n.rect.width()), Some(20.0), "the innermost");
        assert_eq!(under(&nodes, egui::pos2(50.0, 50.0)).map(|n| n.rect.width()), Some(100.0));
    }
}
