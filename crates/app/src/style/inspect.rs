//! 「見た目の調査」(F12): the browser's "inspect element" for the style sheet. 「画面から選ぶ」 (or Ctrl+Shift+C) and a click on the
//! screen picks what is there, on the top layer: the smallest of the marked scopes (`dom.rs`) and of all egui's widgets of the frame
//! (their rectangles from egui, their kind and text from AccessKit, which is on while the inspector is open). An unmarked widget is
//! shown with the scope it is in: the rules and the code line are that scope's, and a value added goes to it. The window shows its chain, where the code marked it, the rules that
//! apply with each value, and changes a value in place in the file (`sheet::set_value`), or adds one (`sheet::add_declaration`). The
//! tab 「画面全体」 edits the tokens (`:root`). A change is written and put in use at once (`save_text`).
//!
//! The window is laid out as an editor's side bar (2026-12-20): 「アウトライン」 (the marked scopes as a tree, `tree`; a row picks its
//! scope), 「選んだもの」 (where it is, the code line, the gaps), then 「プロパティ」: every value the sheet can give, by kind
//! (`GROUPS`), with the value in effect and where it comes from. Changing one writes it: in the rule that gives it, or as a new
//! value in the rule chosen under 「書く先」. 「値を探す」 narrows the properties; 「当てはまる行」 lists the rules as the sheet has them.
//!
//! Ctrl+Shift+X picks what is under the pointer without the picking cover, so a hover text shown there can be picked too (its
//! words changed). A window is named after its title (`window#設定`, `sheet::window_id`): the titles are read with the widgets.
//! The changes of the sheet made here can be undone and redone (↶ ↷, Ctrl+Z / Ctrl+Y with the pointer on the window).
//!
//! Beside the rules: the words of a widget changed in place (`text.rs`: `ui-text.tsv`), the gaps around it drawn and measured
//! (「余白を見る」, `aids::draw_gaps`) with the spacing its scope uses, and a ▲ on the colours under 4.5:1 (`aids`).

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
    picked: Option<Picked>,
    /// The scopes of the last frame (`dom::begin_frame`).
    nodes: Vec<dom::Node>,
    /// egui's widgets of the last frame, while picking (`end_frame`).
    widgets: Vec<Widget>,
    /// The layers back to front, as the last frame ended (the one on top wins a pick).
    layers: Vec<egui::LayerId>,
    /// AccessKit was turned on by the inspector (and was off before: turned off again when it closes).
    accesskit: Option<bool>,
    /// The new declaration: which property, on which selector (an index into `selectors`), with what value.
    add_on: usize,
    /// 「値を探す」: the words the properties are narrowed to.
    filter: String,
    /// The picked one the outline last opened its way to (opened once for each pick, then left to the user).
    revealed: Option<String>,
    /// Raw texts being typed (key: the declaration's place), written when the field is left.
    typing: Option<(String, String)>,
    /// `--inspect SELECTOR`: pick the first scope whose chain ends so, once one is drawn.
    pub pick_when_drawn: Option<String>,
    /// `--inspect-pick X Y`: pick what is there once the widgets are known (screenshots of an unmarked widget).
    pub pick_at: Option<egui::Pos2>,
    /// Ctrl+Shift+X: a hover text shown is picked before what is under the pointer (it opens beside the pointer, not under it).
    tooltip_first: bool,
    /// Where the picked one was, outlined while the window is open.
    picked_rect: Option<egui::Rect>,
    /// 「余白を見る」: the gaps around the picked one drawn over the screen (`--inspect-gaps`).
    pub show_gaps: bool,
    /// The words being typed for the picked widget (its text as written in the code, the new one).
    words: Option<(String, String)>,
    /// The windows' titles by their area (`end_frame`), to name `window` in a chain.
    titles: std::collections::HashMap<egui::Id, String>,
    /// The sheet's text before each change made here, and the ones undone; when the last change was made (a drag is one change).
    undo: Vec<String>,
    redo: Vec<String>,
    last_write: Option<std::time::Instant>,
    msg: String,
}

/// What was picked: where it is (`chain`, the last element the widget itself when it has no mark), the scope whose rules apply to it
/// (`rules`: the whole chain for a marked scope, the chain of the scope it is in for an unmarked widget), and the code line.
#[derive(Clone, Debug, PartialEq)]
struct Picked {
    chain: Vec<El>,
    rules: Vec<El>,
    at: String,
    /// An unmarked widget: its kind and text (「ボタン: 計算」) and size.
    widget: Option<(String, egui::Vec2)>,
    /// The words on it, whole (for changing them).
    text: Option<String>,
    /// The scope it is in (itself, for a scope): where, on which layer, and the gaps used inside.
    scope: Option<(egui::Rect, egui::LayerId, dom::Gaps)>,
    /// The values in effect in that scope (`style::computed`); none for what is in no marked scope (the window's own style then).
    now: Vec<(&'static str, String)>,
}

/// One of egui's widgets of a frame.
#[derive(Clone, Debug)]
struct Widget {
    rect: egui::Rect,
    layer: egui::LayerId,
    /// The kind in a selector (`button`) and its name with its text (「ボタン: 計算」).
    kind: &'static str,
    name: String,
    text: Option<String>,
}

/// The kind of an AccessKit role in a selector, and in Japanese; `None` for the containers (the scopes stand for those).
fn role_kind(role: egui::accesskit::Role) -> Option<(&'static str, &'static str)> {
    use egui::accesskit::Role as R;
    Some(match role {
        R::Button | R::DefaultButton => ("button", "ボタン"),
        R::CheckBox => ("checkbox", "チェックボックス"),
        R::RadioButton => ("radio", "ラジオボタン"),
        R::Label => ("text", "文字"),
        R::Link => ("link", "リンク"),
        R::TextInput | R::MultilineTextInput | R::SearchInput => ("input", "入力欄"),
        R::SpinButton => ("number", "数値"),
        R::Slider => ("slider", "スライダー"),
        R::ComboBox => ("select", "選択"),
        R::Tab => ("tab", "タブ"),
        R::Image => ("image", "画像"),
        R::ProgressIndicator => ("progress", "進み具合"),
        R::MenuItem => ("menuitem", "メニューの項目"),
        _ => return None,
    })
}

fn place(at: &std::panic::Location<'static>) -> String {
    format!("{}:{}", at.file(), at.line())
}

/// What is under `pos`: on the top layer that has something there (`layers` back to front), the smallest rectangle, a scope or a
/// widget. A widget comes with the smallest scope around it on its layer.
fn under(nodes: &[dom::Node], widgets: &[Widget], layers: &[egui::LayerId], titles: &std::collections::HashMap<egui::Id, String>, pos: egui::Pos2) -> Option<(egui::Rect, Picked)> {
    let rank = |l: &egui::LayerId| layers.iter().position(|x| x == l).map_or(-1, |i| i as i64);
    let around = |rect: egui::Rect, layer: egui::LayerId| nodes.iter().filter(|n| n.layer == layer && n.rect.contains(rect.center())).min_by(|a, b| a.rect.area().total_cmp(&b.rect.area()));
    let scope = nodes.iter().filter(|n| n.rect.contains(pos)).map(|n| (rank(&n.layer), n.rect, None, Some(n)));
    let widget = widgets.iter().filter(|w| w.rect.contains(pos)).map(|w| (rank(&w.layer), w.rect, Some(w), around(w.rect, w.layer)));
    let (_, rect, w, n) = scope.chain(widget).max_by(|a, b| a.0.cmp(&b.0).then(b.1.area().total_cmp(&a.1.area())))?;
    let picked = match w {
        None => {
            let n = n?;
            Picked { chain: n.chain.clone(), rules: n.chain.clone(), at: place(n.at), widget: None, text: None, scope: Some((n.rect, n.layer, n.spacing)), now: n.now.clone() }
        }
        Some(w) => {
            // no marked scope around it: a window is its place still (named by its title below)
            let window = || if w.layer.order == egui::Order::Middle && titles.contains_key(&w.layer.id) { vec![El { kind: "window".into(), area: Some(w.layer.id), ..Default::default() }] } else { vec![] };
            let mut chain = n.map(|n| n.chain.clone()).unwrap_or_else(window);
            let rules = chain.clone();
            chain.push(El { kind: w.kind.into(), ..Default::default() });
            let scope = n.map(|n| (n.rect, n.layer, n.spacing));
            let now = n.map(|n| n.now.clone()).unwrap_or_default();
            Picked { chain, rules, at: n.map(|n| place(n.at)).unwrap_or_default(), widget: Some((w.name.clone(), rect.size())), text: w.text.clone(), scope, now }
        }
    };
    let mut picked = picked;
    for el in picked.chain.iter_mut().chain(picked.rules.iter_mut()) {
        if let Some(t) = el.area.and_then(|a| titles.get(&a)) {
            el.name = Some(t.clone());
        }
    }
    Some((rect, picked))
}

/// The hover text shown, if any: the longest text on a tooltip layer.
fn tooltip(widgets: &[Widget]) -> Option<(egui::Rect, Picked)> {
    let w = widgets.iter().filter(|w| w.layer.order == egui::Order::Tooltip && w.text.is_some()).max_by_key(|w| w.text.as_ref().map_or(0, String::len))?;
    let tip = El { kind: "tooltip".into(), ..Default::default() };
    let chain = vec![tip.clone(), El { kind: w.kind.into(), ..Default::default() }];
    Some((w.rect, Picked { chain, rules: vec![tip], at: String::new(), widget: Some((w.name.clone(), w.rect.size())), text: w.text.clone(), scope: None, now: vec![] }))
}

/// A scope picked as itself (not a widget in it).
fn picked_scope(n: &dom::Node) -> Picked {
    Picked { chain: n.chain.clone(), rules: n.chain.clone(), at: place(n.at), widget: None, text: None, scope: Some((n.rect, n.layer, n.spacing)), now: n.now.clone() }
}

/// The scopes as a tree: for each, the scope it is directly in (none for the outermost). One is in another when that one's chain
/// begins its own, on the same layer, around it on the screen; of several, the nearest (the longest chain, then the smallest).
fn tree(nodes: &[dom::Node]) -> Vec<Option<usize>> {
    let keys: Vec<Vec<String>> = nodes.iter().map(|n| n.chain.iter().map(El::plain).collect()).collect();
    (0..nodes.len())
        .map(|i| {
            (0..nodes.len())
                .filter(|j| *j != i && nodes[*j].layer == nodes[i].layer && keys[*j].len() < keys[i].len() && keys[i].starts_with(&keys[*j]) && nodes[*j].rect.expand(0.5).contains_rect(nodes[i].rect))
                .max_by(|a, b| keys[*a].len().cmp(&keys[*b].len()).then(nodes[*b].rect.area().total_cmp(&nodes[*a].rect.area())))
        })
        .collect()
}

/// What the outline was asked: the scope to pick, the one to show on the screen.
#[derive(Default)]
struct OutlineOut {
    pick: Option<usize>,
    hover: Option<egui::Rect>,
}

/// The outline's rows (`Inspector::outline`).
struct Outline<'a> {
    nodes: &'a [dom::Node],
    parents: &'a [Option<usize>],
    kids: &'a [Vec<usize>],
    ids: &'a [egui::Id],
    titles: &'a std::collections::HashMap<egui::Id, String>,
    selected: Option<usize>,
    on_way: &'a [bool],
    reveal: bool,
}

impl Outline<'_> {
    /// What a row says: the scope's own element, after the named ones of egui's between it and its parent (`window#設定 body`).
    fn label(&self, i: usize) -> String {
        let n = &self.nodes[i];
        let from = self.parents[i].map_or(0, |p| self.nodes[p].chain.len());
        let named = |e: &El| match e.area.and_then(|a| self.titles.get(&a)) {
            Some(t) => format!("{}#{t}", e.kind),
            None => e.text(),
        };
        let last = n.chain.len() - 1;
        n.chain[from..].iter().enumerate().filter(|(k, e)| from + k == last || e.name.is_some() || e.area.is_some()).map(|(_, e)| named(e)).collect::<Vec<_>>().join(" ")
    }

    fn row(&self, ui: &mut egui::Ui, i: usize, depth: usize, out: &mut OutlineOut) {
        let name = |ui: &mut egui::Ui, out: &mut OutlineOut| {
            let r = ui.selectable_label(self.selected == Some(i), egui::RichText::new(self.label(i)).monospace()).on_hover_text(i18n::tr("この範囲を選びます"));
            if r.hovered() {
                out.hover = Some(self.nodes[i].rect);
            }
            if r.clicked() {
                out.pick = Some(i);
            }
            if self.reveal && self.selected == Some(i) {
                r.scroll_to_me(Some(egui::Align::Center));
            }
        };
        if self.kids[i].is_empty() {
            ui.horizontal(|ui| {
                ui.add_space(ui.spacing().indent);
                name(ui, out);
            });
            return;
        }
        let mut state = egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), self.ids[i], depth == 0);
        if self.reveal && self.on_way[i] {
            state.set_open(true);
        }
        state.show_header(ui, |ui| name(ui, out)).body(|ui| {
            for k in &self.kids[i] {
                self.row(ui, *k, depth + 1, out);
            }
        });
    }
}

/// The properties by kind, as the window groups them (`Inspector::properties`). `collapsible`, `display` and `as` are the
/// choice 「形」 at the top of the first group.
const GROUPS: &[(&str, &[&str])] = &[
    ("形", &["title", "open", "fold-group", "accordion"]),
    ("色", &["color", "fill", "hover-fill", "active-fill", "border", "background", "box-border", "band-fill", "band-hover-fill"]),
    ("間と大きさ", &["gap", "padding", "min-height", "indent", "rounding", "font-size", "box-padding", "box-rounding"]),
    ("並べ方", &["direction", "align", "width", "min-width", "max-width", "space-before", "space-after", "order"]),
];

/// What a value of this property looks like (the hint of an empty field).
fn example(prop: &str, kind: Kind) -> &'static str {
    match (prop, kind) {
        ("title", _) => "題",
        ("fold-group", _) => "組",
        ("direction", _) => "row",
        ("align", _) => "center",
        (_, Kind::Color) => "#ffffff",
        (_, Kind::Number) => "4",
        (_, Kind::Pair) => "8 3",
        (_, Kind::Switch) => "true",
        (_, Kind::Text) => "1 #808080",
    }
}

/// The selectors offered for a new declaration on the chain: the element alone, with its nearest named ancestor, and the whole chain.
fn selectors(chain: &[El]) -> Vec<String> {
    let Some(last) = chain.last() else { return vec![] };
    // (a rule is for the element however it is now; with its state as a choice of its own: `section:open`)
    let mut out = vec![last.plain()];
    if !last.states.is_empty() {
        out.push(last.text());
    }
    if let Some(named) = chain[..chain.len() - 1].iter().rev().find(|e| e.name.is_some()) {
        out.push(format!("{} {}", named.plain(), last.plain()));
    }
    let all = chain.iter().map(El::plain).filter(|t| !t.is_empty()).collect::<Vec<_>>().join(" ");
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
        // what is under the pointer, with no cover: a hover text stays up and can be picked
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::CTRL | egui::Modifiers::SHIFT, egui::Key::X))
            && let Some(pos) = ctx.pointer_latest_pos()
        {
            self.open = true;
            self.pick_at = Some(pos);
            self.tooltip_first = true;
            self.tab = Tab::Picked;
        }
        dom::RECORD.store(self.open, std::sync::atomic::Ordering::Relaxed);
        // the kinds and texts of egui's widgets come from AccessKit: on while open (a screen reader's stays on after)
        match (self.open, self.accesskit) {
            (true, None) => {
                self.accesskit = Some(ctx.accesskit_node_builder(egui::accesskit_root_id(), |_| ()).is_some());
                ctx.enable_accesskit();
            }
            (true, Some(_)) => ctx.enable_accesskit(),
            (false, Some(was_on)) => {
                if !was_on {
                    ctx.disable_accesskit();
                }
                self.accesskit = None;
            }
            (false, None) => {}
        }
        if !self.open {
            self.picking = false;
            self.widgets.clear();
            return None;
        }
        // the first frame with the inspector open has no scopes yet: keep the last list until one comes
        if !nodes.is_empty() {
            self.nodes = nodes;
        }
        ctx.request_repaint_after(std::time::Duration::from_millis(200));
        if let Some(want) = self.pick_when_drawn.clone()
            && let Some(n) = self.nodes.iter().find(|n| dom::chain_text(&n.chain).ends_with(&want) || dom::chain_key(&n.chain).ends_with(&want))
        {
            (self.picked, self.picked_rect) = (Some(picked_scope(n)), Some(n.rect));
            self.pick_when_drawn = None;
        }
        if let Some(pos) = self.pick_at {
            self.picking = true;
            let tip = if self.tooltip_first { tooltip(&self.widgets) } else { None };
            if !self.widgets.is_empty()
                && let Some((rect, picked)) = tip.or_else(|| under(&self.nodes, &self.widgets, &self.layers, &self.titles, pos))
            {
                (self.picked, self.picked_rect, self.picking, self.pick_at, self.words, self.tooltip_first) = (Some(picked), Some(rect), false, None, None, false);
            }
        }
        if self.picking && self.pick_at.is_none() {
            self.pick_overlay(ctx);
        } else if let Some(rect) = self.picked_rect.filter(|_| self.tab == Tab::Picked) {
            match self.picked.as_ref().and_then(|p| p.scope).filter(|_| self.show_gaps) {
                Some((scope, layer, _)) => {
                    let others: Vec<egui::Rect> = self.widgets.iter().filter(|w| w.layer == layer && scope.contains_rect(w.rect)).map(|w| w.rect).collect();
                    super::aids::draw_gaps(ctx, rect, scope, &others);
                }
                None => {
                    ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::new("style_picked"))).rect_stroke(rect, 2.0, egui::Stroke::new(2.0, crate::theme::info()), egui::StrokeKind::Outside);
                }
            }
        }
        self.window(ctx);
        (!self.msg.is_empty()).then(|| std::mem::take(&mut self.msg))
    }

    /// At the end of a frame, while picking or showing the gaps: egui's widgets of the frame with their kinds and texts, and the
    /// order of the layers.
    pub fn end_frame(&mut self, ctx: &egui::Context) {
        if !self.open || !(self.picking || self.show_gaps || self.pick_at.is_some()) {
            return;
        }
        let skip = [egui::Id::new("style_pick"), egui::Id::new("style_inspector"), egui::Id::new("style_picked")];
        let rects: Vec<(egui::LayerId, egui::Rect, egui::Id, egui::Sense)> =
            ctx.viewport(|v| v.this_pass.widgets.layers().filter(|(l, _)| !skip.contains(&l.id)).flat_map(|(l, ws)| ws.iter().map(move |w| (*l, w.rect, w.id, w.sense))).collect());
        self.widgets = rects
            .into_iter()
            .filter(|(_, r, _, _)| r.is_positive())
            .filter_map(|(layer, rect, id, sense)| {
                let (role, text) = ctx.accesskit_node_builder(id, |n| (n.role(), n.label().or(n.value()).map(str::to_owned)))?;
                // a target drawn by the code itself (a tile of the parts list, the canvas) has no role but takes clicks or drags
                let (kind, ja) = role_kind(role).or_else(|| (sense.senses_click() || sense.senses_drag()).then_some(("area", "クリックできる所")))?;
                let whole = text.clone().filter(|t| !t.trim().is_empty());
                let text = text.map(|t| t.split_whitespace().collect::<Vec<_>>().join(" ")).filter(|t| !t.is_empty());
                let name = match text {
                    Some(t) if t.chars().count() > 24 => format!("{ja}: {}…", t.chars().take(24).collect::<String>()),
                    Some(t) => format!("{ja}: {t}"),
                    None => ja.to_string(),
                };
                Some(Widget { rect, layer, kind, name, text: whole })
            })
            .collect();
        // a window's title: the text in it whose name is the window's area (egui names the area after the title)
        for w in &self.widgets {
            if let Some(t) = &w.text
                && sheet::window_id(t) == w.layer.id
            {
                self.titles.insert(w.layer.id, t.clone());
            }
        }
        self.layers = ctx.memory(|m| m.layer_ids().collect());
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
            if let Some((rect, picked)) = under(&self.nodes, &self.widgets, &self.layers, &self.titles, pos) {
                let accent = super::color("accent", crate::theme::ACCENT);
                painter.rect_filled(rect, 2.0, accent.gamma_multiply(0.25));
                painter.rect_stroke(rect, 2.0, egui::Stroke::new(2.0, crate::theme::info()), egui::StrokeKind::Outside);
                let label = match &picked.widget {
                    Some((name, _)) => format!("{name}   ({})", dom::chain_text(&picked.rules)),
                    None => dom::chain_text(&picked.chain),
                };
                let at = egui::pos2(rect.left(), (rect.top() - 18.0).max(screen.top()));
                let g = painter.layout_no_wrap(label, egui::FontId::proportional(12.0), egui::Color32::WHITE);
                painter.rect_filled(egui::Rect::from_min_size(at, g.size()).expand(3.0), 3.0, egui::Color32::from_black_alpha(220));
                painter.galley(at, g, egui::Color32::WHITE);
                if resp.clicked() {
                    self.picked = Some(picked);
                    self.picked_rect = Some(rect);
                    self.words = None;
                    self.tab = Tab::Picked;
                    self.picking = false;
                    self.add_on = 0;
                }
            }
        });
    }

    fn window(&mut self, ctx: &egui::Context) {
        let mut open = self.open;
        egui::Window::new(i18n::tr("見た目の調査")).id(egui::Id::new("style_inspector")).open(&mut open).default_width(470.0).max_width(600.0).resizable([true, false]).default_pos(egui::pos2(ctx.content_rect().right() - 460.0, 60.0)).show(ctx, |ui| {
            let file = super::live_file();
            ui.horizontal(|ui| {
                ui.label(i18n::tr("表"));
                match &file {
                    Some(p) => ui.monospace(p.display().to_string()).on_hover_text(i18n::tr("この表を保存すると、0.5 秒ほどで画面に効きます。ここで値を変えたときも、この表に書き戻します")),
                    None => ui.weak(i18n::tr("exe に組み込んだ表 (値を変えると、アプリのデータのフォルダに ui.css を作って書きます)")),
                };
            });
            self.undo_row(ui);
            let sheet = super::sheet();
            if let Some(e) = sheet.errors.first() {
                ui.colored_label(crate::theme::warn(), i18n::trf!("読めない所: {e}"));
            }
            ui.horizontal(|ui| {
                ui.selectable_value(&mut self.tab, Tab::Picked, i18n::tr("選んだ部品"));
                ui.selectable_value(&mut self.tab, Tab::Tokens, i18n::tr("画面全体 (:root)"));
            });
            ui.separator();
            egui::ScrollArea::vertical().max_height(ctx.content_rect().height() - 200.0).min_scrolled_height(ctx.content_rect().height() - 200.0).show(ui, |ui| match self.tab {
                Tab::Picked => self.picked_tab(ui, &sheet),
                Tab::Tokens => self.tokens_tab(ui, &sheet),
            });
        });
        self.open = open;
    }

    fn picked_tab(&mut self, ui: &mut egui::Ui, sheet: &Sheet) {
        ui.horizontal(|ui| {
            let label = if self.picking { i18n::tr("画面の部品をクリック… (Esc でやめる)") } else { i18n::tr("画面から選ぶ") };
            if ui.selectable_label(self.picking, label).on_hover_text(i18n::tr("押してから画面の部品をクリックすると、その部品に当てはまる行が出ます (Ctrl+Shift+C でも)。いちばん上の窓の、いちばん小さい部品か範囲が選ばれます")).clicked() {
                self.picking = !self.picking;
            }
            ui.add(egui::TextEdit::singleline(&mut self.filter).hint_text(i18n::tr("値を探す (名前か説明)")).desired_width(f32::INFINITY))
                .on_hover_text(i18n::tr("下のプロパティを、値の名前 (gap・fill など) か説明の言葉 (余白・色 など) で絞り込みます"));
        });
        self.outline(ui);
        let Some(picked) = self.picked.clone() else {
            ui.weak(i18n::tr("まだ選んでいません。画面から選ぶか、上のアウトラインの行を押します。どの部品でも選べます"));
            return;
        };
        let (chain, at) = (picked.rules.clone(), picked.at.clone());
        egui::CollapsingHeader::new(i18n::tr("選んだもの")).id_salt("style_info").default_open(true).show(ui, |ui| {
            egui::Grid::new("style_picked").num_columns(2).spacing([10.0, 4.0]).show(ui, |ui| {
                if let Some((name, size)) = &picked.widget {
                    ui.label(i18n::tr("部品"));
                    ui.label(format!("{name}  ({:.0} × {:.0})", size.x, size.y));
                    ui.end_row();
                }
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
                if let Some((_, _, g)) = picked.scope {
                    ui.label(i18n::tr("間"));
                    ui.horizontal_wrapped(|ui| {
                        let n = sheet::number_text;
                        ui.monospace(i18n::trf!("部品どうし {} × {}・ボタンの中 {} × {}・高さ {}・字下げ {}", n(g.item.x), n(g.item.y), n(g.button.x), n(g.button.y), n(g.height), n(g.indent)))
                            .on_hover_text(i18n::tr("この範囲の中で使われている間 (表の gap・padding・min-height・indent、無ければ画面全体の item-gap・row-gap・button-padding・interact-height・indent)"));
                    });
                    ui.end_row();
                }
            });
            ui.checkbox(&mut self.show_gaps, i18n::tr("余白を見る")).on_hover_text(i18n::tr("選んだものと、まわりの部品・範囲の縁までの距離を画面に描きます (橙の線と数。単位は画面の点)。範囲の縁は橙の枠、ほかの部品は青"));
            self.words_row(ui, &picked);
            if picked.widget.is_some() {
                ui.add(egui::Label::new(egui::RichText::new(i18n::tr("表で名前の付いていない部品です。下の値は、入っている範囲 (場所) のもので、その中の印の付いた所 (主なボタン・見出し・区切りなど) とその中の部品に効きます")).weak()).wrap());
            }
        });
        self.properties(ui, sheet, &picked);
    }

    /// 「アウトライン」: the marked scopes of the last frame as a tree (`tree`). A row picks its scope, the pointer on it shows the
    /// scope on the screen; the way to the picked one opens when another is picked.
    fn outline(&mut self, ui: &mut egui::Ui) {
        let nodes = std::mem::take(&mut self.nodes);
        let parents = tree(&nodes);
        let mut kids: Vec<Vec<usize>> = vec![vec![]; nodes.len()];
        let mut roots = vec![];
        for (i, p) in parents.iter().enumerate() {
            match p {
                Some(p) => kids[*p].push(i),
                None => roots.push(i),
            }
        }
        let by_place = |a: &usize, b: &usize| (nodes[*a].rect.top(), nodes[*a].rect.left()).partial_cmp(&(nodes[*b].rect.top(), nodes[*b].rect.left())).unwrap_or(std::cmp::Ordering::Equal);
        kids.iter_mut().for_each(|k| k.sort_by(by_place));
        roots.sort_by(by_place);
        // the picked scope among them (the same chain; of several, the one where it was), and the way down to it
        let picked = self.picked.as_ref().map(|p| (dom::chain_key(&p.rules), p.scope.map(|(r, _, _)| r)));
        let selected = picked.as_ref().and_then(|(key, rect)| {
            let same = |i: &usize| dom::chain_key(&nodes[*i].chain) == *key;
            let there = |i: &usize| rect.is_some_and(|r| (nodes[*i].rect.min - r.min).length() < 1.0);
            (0..nodes.len()).filter(same).find(there).or_else(|| (0..nodes.len()).find(same))
        });
        let mut on_way = vec![false; nodes.len()];
        let mut up = selected.and_then(|s| parents[s]);
        while let Some(i) = up {
            on_way[i] = true;
            up = parents[i];
        }
        let sign = picked.as_ref().map(|(k, r)| format!("{k} {:?}", r.map(|r| r.min)));
        let reveal = sign != self.revealed && selected.is_some();
        if reveal {
            self.revealed = sign;
        }
        // (told apart when several have the same chain: by which of them it is)
        let mut seen = std::collections::HashMap::new();
        let ids: Vec<egui::Id> = nodes
            .iter()
            .map(|n| {
                let key = dom::chain_key(&n.chain);
                let nth = seen.entry(key.clone()).or_insert(0usize);
                *nth += 1;
                egui::Id::new(("style_outline", key, *nth))
            })
            .collect();
        let mut out = OutlineOut::default();
        let title = i18n::trf!("アウトライン ({})", nodes.len());
        egui::CollapsingHeader::new(title).id_salt("style_outline_head").default_open(true).show(ui, |ui| {
            if nodes.is_empty() {
                ui.weak(i18n::tr("印の付いた範囲がまだありません"));
            }
            egui::ScrollArea::vertical().id_salt("style_outline_scroll").max_height(190.0).auto_shrink([false, true]).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                let view = Outline { nodes: &nodes, parents: &parents, kids: &kids, ids: &ids, titles: &self.titles, selected, on_way: &on_way, reveal };
                for r in &roots {
                    view.row(ui, *r, 0, &mut out);
                }
            });
        });
        if let Some(rect) = out.hover {
            ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Tooltip, egui::Id::new("style_outline"))).rect_stroke(rect, 2, egui::Stroke::new(2.0, crate::theme::warn()), egui::StrokeKind::Outside);
        }
        if let Some(i) = out.pick {
            let n = &nodes[i];
            let mut p = picked_scope(n);
            for el in p.chain.iter_mut().chain(p.rules.iter_mut()) {
                if let Some(t) = el.area.and_then(|a| self.titles.get(&a)) {
                    el.name = Some(t.clone());
                }
            }
            (self.picked, self.picked_rect, self.words) = (Some(p), Some(n.rect), None);
            self.add_on = 0;
        }
        self.nodes = nodes;
    }

    /// 「プロパティ」: every value the sheet can give the picked place, by kind, each with the value in effect and where it comes
    /// from. Changing one writes it: in the rule that gives it now, or as a new value in the rule chosen under 「書く先」.
    fn properties(&mut self, ui: &mut egui::Ui, sheet: &Sheet, picked: &Picked) {
        let chain = &picked.rules;
        let sels = selectors(chain);
        self.add_on = self.add_on.min(sels.len().saturating_sub(1));
        let target = sels.get(self.add_on).cloned().unwrap_or_default();
        ui.horizontal(|ui| {
            ui.strong(i18n::tr("プロパティ"));
            ui.label(i18n::tr("書く先"));
            egui::ComboBox::from_id_salt("style_add_on").width(200.0).selected_text(&target).show_ui(ui, |ui| {
                for (i, s) in sels.iter().enumerate() {
                    ui.selectable_value(&mut self.add_on, i, s);
                }
            })
            .response
            .on_hover_text(i18n::tr("まだ表に無い値を変えたとき、どの行に書くか: この種類とクラスのもの全部、いまの状態のときだけ、名前の付いた先祖の中だけ、いまの場所そのものだけ。もう表にある値 (太字) は、その値のある行で変わります"));
        });
        let own;
        let now = if picked.now.is_empty() {
            own = super::computed(&ui.ctx().style_of(ui.ctx().theme()));
            &own
        } else {
            &picked.now
        };
        let applied = sheet.applied(chain);
        let in_window = picked.scope.is_some_and(|(_, l, _)| l.order != egui::Order::Background);
        let words = self.filter.trim().to_lowercase();
        let wanted = |prop: &str, tip: &str| words.is_empty() || prop.contains(&words) || tip.to_lowercase().contains(&words) || i18n::tr_dyn(tip).to_lowercase().contains(&words);
        let section = chain.last().is_some_and(|e| e.kind == "section");
        for (title, props) in GROUPS {
            let rows: Vec<(&str, &str)> = props.iter().filter_map(|p| super::PROPERTIES.iter().find(|(n, _, _)| n == p).map(|(n, t, _)| (*n, *t))).filter(|(p, t)| wanted(p, t)).collect();
            let shape = *title == "形" && !section && (words.is_empty() || "形 shape".contains(&words));
            if rows.is_empty() && !shape {
                continue;
            }
            // (a search opens what it finds)
            let head = egui::CollapsingHeader::new(i18n::tr_ctx("見た目", title)).id_salt(("style_group", *title)).default_open(true);
            let head = if words.is_empty() { head } else { head.open(Some(true)) };
            head.show(ui, |ui| {
                egui::Grid::new(("style_props", *title)).num_columns(4).spacing(GRID_GAP).show(ui, |ui| {
                    if shape {
                        self.shape_row(ui, sheet, chain, &target);
                    }
                    for (prop, tip) in rows {
                        let low = applied.get(prop).and_then(|a| super::color_of(&a.value)).and_then(|c| super::aids::rule_contrast(prop, c, &applied, ui.visuals(), in_window));
                        let current = now.iter().find(|(p, _)| *p == prop).map(|(_, v)| v.as_str());
                        self.prop_row(ui, sheet, chain, &target, prop, tip, applied.get(prop), current, low);
                    }
                });
            });
        }
        // every rule that applies, as the sheet has them (also the values another rule overrides)
        let rules = sheet.matching(chain);
        if !rules.is_empty() && words.is_empty() {
            egui::CollapsingHeader::new(i18n::trf!("当てはまる行 ({})", rules.len())).id_salt("style_rules").default_open(false).show(ui, |ui| {
                // most specific last in the list, so the one in force is at the bottom, as the sheet reads
                for &ri in &rules {
                    let r = &sheet.rules[ri];
                    ui.horizontal(|ui| {
                        ui.strong(&r.selector.text);
                        ui.weak(i18n::trf!("{} 行目", r.line));
                    });
                    ui.indent(("rule", ri), |ui| {
                        egui::Grid::new(("style_rule", ri)).num_columns(4).spacing(GRID_GAP).show(ui, |ui| {
                            for (di, d) in r.decls.iter().enumerate() {
                                let in_force = applied.get(&d.prop).is_some_and(|a| a.rule == ri && a.decl == di);
                                self.decl_row(ui, sheet, d, in_force, None);
                            }
                        });
                    });
                }
            });
        }
    }

    /// The shape as one choice: `collapsible`, `open`, `display` and `as` written together in the rule of 「書く先」.
    fn shape_row(&mut self, ui: &mut egui::Ui, sheet: &Sheet, chain: &[El], target: &str) {
        ui.monospace(i18n::tr_ctx("見た目", "形"));
        let now = sheet::Shape::of(&sheet.applied(chain), &super::tokens());
        let mut pick = now;
        egui::ComboBox::from_id_salt("style_shape").width(180.0).selected_text(i18n::tr_dyn(now.label())).show_ui(ui, |ui| {
            // (a pull-down is a shape of the bars that choose one of several only)
            let chooser = chain.last().is_some_and(|e| e.kind == "segment" || e.kind == "tabs");
            for s in sheet::Shape::ALL.into_iter().filter(|s| chooser || *s != sheet::Shape::Dropdown) {
                ui.selectable_value(&mut pick, s, i18n::tr_dyn(s.label()));
            }
        })
        .response
        .on_hover_text(i18n::tr("この範囲を開け閉めできる帯に入れる・隠す。切り替えの列とタブはプルダウンにもできます。選ぶと、「書く先」の行に collapsible・open・display・as をまとめて書きます (そのまま、で消します)。閉じた範囲や隠した範囲は画面から選べなくなりますが、上のアウトラインからは選べます"));
        ui.label("");
        ui.label("");
        ui.end_row();
        if pick != now && !target.is_empty() {
            let text = sheet::set_shape(&sheet.text, target, pick);
            self.write(ui.ctx(), text);
        }
    }

    /// One property as a row of the 4-column grid: its name (strong when the sheet gives it here), an editor by its kind with the
    /// value in effect, where the value comes from, and × to take it out of the sheet.
    #[allow(clippy::too_many_arguments)]
    fn prop_row(&mut self, ui: &mut egui::Ui, sheet: &Sheet, chain: &[El], target: &str, prop: &'static str, tip: &str, given: Option<&sheet::Applied>, current: Option<&str>, low: Option<f32>) {
        let decl = given.map(|a| (&sheet.rules[a.rule], &sheet.rules[a.rule].decls[a.decl]));
        ui.horizontal(|ui| {
            if let Some(r) = low {
                ui.colored_label(crate::theme::warn(), "▲").on_hover_text(i18n::trf!("読みにくい: 文字と地のコントラストが {r:.1}:1 (4.5:1 以上に)"));
            }
            let name = egui::RichText::new(prop).monospace();
            ui.label(if decl.is_some() { name.strong() } else { name }).on_hover_text(i18n::tr_dyn(tip));
        });
        // the new text of the value, from the editor, the field or the sheet's colours
        let key = match decl {
            Some((_, d)) => format!("{}:{}", d.line, d.span.start),
            None => format!("new:{prop}"),
        };
        let shown = decl.map(|(_, d)| d.value.as_str()).or(current).unwrap_or("");
        let kind = super::PROPERTIES.iter().find(|(p, _, _)| *p == prop).map_or(Kind::Text, |(_, _, k)| *k);
        let mut new = None;
        ui.horizontal(|ui| {
            if shown.is_empty() && kind == Kind::Switch {
                // not said anywhere: off
                let mut on = false;
                if ui.checkbox(&mut on, "").changed() {
                    new = Some(on.to_string());
                }
            } else if let Some(v) = edit_value(ui, prop, shown) {
                new = Some(v);
            }
            let mut text = match &self.typing {
                Some((k, t)) if *k == key => t.clone(),
                _ => decl.map(|(_, d)| d.value.clone()).unwrap_or_default(),
            };
            let hint = if shown.is_empty() { example(prop, kind) } else { shown };
            let resp = ui.add_sized([112.0, ui.spacing().interact_size.y], egui::TextEdit::singleline(&mut text).hint_text(hint).font(egui::TextStyle::Monospace).vertical_align(egui::Align::Center));
            if resp.changed() {
                self.typing = Some((key.clone(), text.clone()));
            }
            if resp.lost_focus() && self.typing.as_ref().is_some_and(|(k, _)| *k == key) {
                self.typing = None;
                let was = decl.map(|(_, d)| d.value.as_str()).unwrap_or("");
                if text.trim() != was && !text.trim().is_empty() {
                    new = Some(text.trim().to_string());
                }
            }
            if kind == Kind::Color
                && let Some(name) = palette(ui, sheet)
            {
                new = Some(format!("var({name})"));
            }
        });
        // where the value comes from
        match decl {
            Some((r, _)) => ui.weak(&r.selector.text).on_hover_text(i18n::trf!("表の {} 行目のこの行の値です。変えるとその行が変わります", r.line)),
            None => match super::origin(sheet, chain, prop) {
                super::Origin::Rule(sel, line, _) => ui.weak(i18n::trf!("先祖 {sel}")).on_hover_text(i18n::trf!("この場所を囲む範囲の行 ({line} 行目) の値を受け継いでいます。ここで変えると、「書く先」の行に書きます")),
                super::Origin::Token(names) => {
                    let r = ui.link(names.join("・")).on_hover_text(i18n::tr("画面全体のトークンの値です。押すと「画面全体」のタブを開きます (そこで変えると、同じトークンを使う全部が変わります)。ここで変えると、「書く先」の行に書きます"));
                    if r.clicked() {
                        self.tab = Tab::Tokens;
                    }
                    r
                }
                super::Origin::Code => ui.weak(i18n::tr("既定")).on_hover_text(i18n::tr("表にもトークンにも無く、コードに書いた値です。ここで変えると、「書く先」の行に書きます")),
            },
        };
        match decl {
            Some((_, d)) => {
                if ui.small_button("×").on_hover_text(i18n::tr("この値を表から消します。消すと、もっと広く当てはまる行の値か、既定の値に戻ります (「元に戻す」で戻せます)")).clicked() {
                    self.typing = None;
                    self.write(ui.ctx(), sheet::remove_declaration(&sheet.text, &d.span));
                    new = None;
                }
            }
            None => {
                ui.label("");
            }
        }
        ui.end_row();
        if let Some(v) = new {
            let text = match decl {
                Some((_, d)) => sheet::set_value(&sheet.text, &d.span, &v),
                None if target.is_empty() => return,
                None => {
                    let close = sheet.rules.iter().find(|r| r.selector.text == target).map(|r| r.close);
                    sheet::add_declaration(&sheet.text, close, target, prop, &v)
                }
            };
            self.write(ui.ctx(), text);
        }
    }

    /// One declaration: its name, an editor by its kind, and its text.
    /// One value of the sheet as a row of a 4-column grid (name, editor, text, ×), so the rows of a rule line up.
    fn decl_row(&mut self, ui: &mut egui::Ui, sheet: &Sheet, d: &sheet::Decl, in_force: bool, warn: Option<String>) {
        {
            ui.horizontal(|ui| {
                if let Some(w) = warn {
                    ui.colored_label(crate::theme::warn(), "▲").on_hover_text(w);
                }
                let name = egui::RichText::new(&d.prop).monospace();
                let name = if in_force { name } else { name.strikethrough().weak() };
                let tip = super::PROPERTIES.iter().find(|(p, _, _)| *p == d.prop).map_or("", |(_, t, _)| *t);
                ui.label(name).on_hover_text(if in_force { i18n::tr(tip).to_string() } else { i18n::trf!("{tip} (もっと当てはまる行の値が効いています)").to_string() });
            });
            let new = ui.horizontal(|ui| edit_value(ui, &d.prop, &d.value)).inner;
            if let Some(new) = new {
                self.write(ui.ctx(), sheet::set_value(&sheet.text, &d.span, &new));
            }
            // the text itself, written when the field is left
            let key = format!("{}:{}", d.line, d.span.start);
            let mut text = match &self.typing {
                Some((k, t)) if *k == key => t.clone(),
                _ => d.value.clone(),
            };
            let resp = ui.add_sized([140.0, ui.spacing().interact_size.y], egui::TextEdit::singleline(&mut text).font(egui::TextStyle::Monospace).vertical_align(egui::Align::Center));
            if resp.changed() {
                self.typing = Some((key.clone(), text.clone()));
            }
            if resp.lost_focus() && self.typing.as_ref().is_some_and(|(k, _)| *k == key) {
                self.typing = None;
                if text != d.value {
                    self.write(ui.ctx(), sheet::set_value(&sheet.text, &d.span, &text));
                }
            }
            // out of the sheet (↶ brings it back)
            if ui.small_button("×").on_hover_text(i18n::tr("この値を表から消します。消すと、もっと広く当てはまる行の値か、既定の値に戻ります (「元に戻す」で戻せます)")).clicked() {
                self.typing = None;
                self.write(ui.ctx(), sheet::remove_declaration(&sheet.text, &d.span));
            }
            ui.end_row();
        }
    }

    fn tokens_tab(&mut self, ui: &mut egui::Ui, sheet: &Sheet) {
        ui.weak(i18n::tr("画面全体の決まり。パネルの明るさ (設定 → 表示) によって :root.light か :root.dark の値が上に重なります"));
        let hard = super::aids::hard_to_read(ui.visuals());
        for (t, g, r) in &hard {
            ui.colored_label(crate::theme::warn(), i18n::trf!("▲ {t} の文字が {g} の地の上で読みにくい: {r:.1}:1 (4.5:1 以上に)"));
        }
        let light = crate::theme::is_light();
        let theme = if light { "light" } else { "dark" };
        for r in sheet.rules.iter().filter(|r| r.selector.is_root() && r.selector.parts[0].classes.iter().all(|c| c == theme)) {
            ui.horizontal(|ui| {
                ui.strong(&r.selector.text);
                ui.weak(i18n::trf!("{} 行目", r.line));
            });
            ui.indent(("tokens", r.line), |ui| {
                egui::Grid::new(("style_tokens", r.line)).num_columns(4).spacing(GRID_GAP).show(ui, |ui| {
                    for d in &r.decls {
                        let warn = hard.iter().filter(|(t, g, _)| *t == d.prop || *g == d.prop).map(|(t, g, r)| format!("{t} / {g}: {r:.1}:1")).collect::<Vec<_>>();
                        let warn = (!warn.is_empty()).then(|| i18n::trf!("読みにくい組 (4.5:1 未満): {}", warn.join("、")));
                        self.decl_row(ui, sheet, d, true, warn);
                    }
                });
            });
        }
    }

    /// The words of the picked widget, changed in place (`text.rs`). Only on the Japanese screen: the change is keyed by the text in
    /// the code, and the English one comes from its table.
    fn words_row(&mut self, ui: &mut egui::Ui, picked: &Picked) {
        let Some(shown) = picked.text.clone() else { return };
        let original = i18n::original_of(&shown);
        let changed = original != shown;
        if self.words.as_ref().is_none_or(|(k, _)| *k != original) {
            self.words = Some((original.clone(), shown.clone()));
        }
        ui.add_space(crate::theme::SPACE_S);
        ui.horizontal(|ui| {
            ui.label(i18n::tr("文字"));
            if changed {
                ui.weak(i18n::trf!("(コードでは「{original}」)"));
            }
        });
        let Some((_, typed)) = self.words.as_mut() else { return };
        ui.add(egui::TextEdit::multiline(typed).desired_rows(1).desired_width(f32::INFINITY));
        let why = (!i18n::is_ja()).then_some("文言の変更は日本語の画面だけです (英語の画面は訳の表 crates/i18n/en/*.tsv から出ます)");
        let typed = typed.clone();
        ui.horizontal(|ui| {
            let same = typed == shown;
            if crate::widgets::unless(ui, why.or(same.then_some("文字がまだ同じです")), egui::Button::new(i18n::tr("書き換える")))
                .on_hover_text(i18n::tr("この文字を出すように、表の横の ui-text.tsv に書き、すぐ画面に出します。コードに入れるには python tools/apply_ui_text.py。数を埋めた文やコードで組み立てた文は、元の文と合わないので変わりません (そのときはコードを直します)"))
                .clicked()
            {
                self.set_words(&original, Some(&typed));
            }
            if changed && crate::widgets::unless(ui, why, egui::Button::new(i18n::tr("元に戻す"))).on_hover_text(i18n::tr("ui-text.tsv からこの変更を外し、コードの文に戻します")).clicked() {
                self.set_words(&original, None);
            }
        });
    }

    fn set_words(&mut self, original: &str, new: Option<&str>) {
        self.msg = match super::text::set(original, new) {
            Ok(p) => format!("文言を書き換えました: {}", p.display()),
            Err(e) => e,
        };
        // the widget's words change on the next frame: keep the picked one and read them again
        if let Some(p) = self.picked.as_mut() {
            p.text = Some(new.unwrap_or(original).to_string());
        }
        self.words = None;
    }

    /// ↶ ↷ and their keys (only with the pointer on this window: Ctrl+Z elsewhere is the schematic's or the board's).
    fn undo_row(&mut self, ui: &mut egui::Ui) {
        let here = ui.ctx().pointer_latest_pos().and_then(|p| ui.ctx().layer_id_at(p)).is_some_and(|l| l.id == egui::Id::new("style_inspector"));
        let (z, y) = ui.ctx().input_mut(|i| {
            let z = here && i.consume_key(egui::Modifiers::COMMAND, egui::Key::Z);
            let y = here && (i.consume_key(egui::Modifiers::COMMAND, egui::Key::Y) || i.consume_key(egui::Modifiers::COMMAND | egui::Modifiers::SHIFT, egui::Key::Z));
            (z, y)
        });
        let mut back = z;
        let mut again = y;
        ui.horizontal(|ui| {
            let none = (self.undo.is_empty()).then_some("この窓で変えた値はまだありません");
            back |= crate::widgets::unless(ui, none, egui::Button::new(i18n::tr("元に戻す"))).on_hover_text(i18n::tr("この窓で変えた表を 1 つ前に戻します (窓の上で Ctrl+Z)。ドラッグ 1 回は 1 つ。表をエディタで直した分も、戻すと戻ります")).clicked();
            let none = (self.redo.is_empty()).then_some("元に戻した変更はありません");
            again |= crate::widgets::unless(ui, none, egui::Button::new(i18n::tr("やり直す"))).on_hover_text(i18n::tr("元に戻した変更をもう一度 (窓の上で Ctrl+Y)")).clicked();
        });
        if back {
            self.undo_step(ui.ctx());
        }
        if again {
            self.redo_step(ui.ctx());
        }
    }

    fn undo_step(&mut self, ctx: &egui::Context) {
        if let Some(t) = self.undo.pop() {
            self.redo.push(super::sheet().text.clone());
            self.save(ctx, &t, "見た目の表を 1 つ前に戻しました");
            self.last_write = None;
        }
    }

    fn redo_step(&mut self, ctx: &egui::Context) {
        if let Some(t) = self.redo.pop() {
            self.undo.push(super::sheet().text.clone());
            self.save(ctx, &t, "見た目の表の変更をやり直しました");
            self.last_write = None;
        }
    }

    /// A change of the sheet: the text before it kept for undo (one for a drag: changes less than a second apart are one).
    fn write(&mut self, ctx: &egui::Context, text: String) {
        if self.last_write.is_none_or(|t| t.elapsed().as_secs_f32() > 0.8) {
            self.undo.push(super::sheet().text.clone());
            if self.undo.len() > 200 {
                self.undo.remove(0);
            }
        }
        self.last_write = Some(std::time::Instant::now());
        self.redo.clear();
        self.save(ctx, &text, "見た目の表を書き換えました");
    }

    fn save(&mut self, ctx: &egui::Context, text: &str, what: &str) {
        self.msg = match super::save_text(ctx, text) {
            Ok(p) => format!("{what}: {}", p.display()),
            Err(e) => e,
        };
    }

}

/// The gap between the columns and rows of the window's tables (the rules' values, the values in effect, the new value).
const GRID_GAP: [f32; 2] = [8.0, 3.0];

/// The sheet's own colours (the colour tokens of `:root` in the panels' theme now) as a palette of swatches in a pop-up: the
/// name of the one clicked. A value written `var(name)` follows the token when it changes.
fn palette(ui: &mut egui::Ui, sheet: &Sheet) -> Option<String> {
    let tokens = sheet.tokens(crate::theme::is_light());
    let mut colours: Vec<(&String, egui::Color32)> = tokens.iter().filter_map(|(k, v)| Some((k, super::color_of(&sheet::resolve(v, &tokens))?))).collect();
    colours.sort_by(|a, b| a.0.cmp(b.0));
    let mut picked = None;
    ui.menu_button(i18n::tr("表の色…"), |ui| {
        ui.weak(i18n::tr("表のトークンの色です。選ぶと var(名前) と書き、トークンを変えると一緒に変わります"));
        ui.set_max_width(264.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
            for (name, c) in &colours {
                let (rect, resp) = ui.allocate_exact_size(egui::vec2(22.0, 22.0), egui::Sense::click());
                ui.painter().rect_filled(rect, 3, *c);
                let edge = if resp.hovered() { ui.visuals().strong_text_color() } else { ui.visuals().weak_text_color() };
                ui.painter().rect_stroke(rect, 3, egui::Stroke::new(1.0, edge), egui::StrokeKind::Inside);
                if resp.on_hover_text(format!("{name}  {}", sheet::color_text(*c))).clicked() {
                    picked = Some(name.to_string());
                    ui.close();
                }
            }
        });
    })
    .response
    .on_hover_text(i18n::tr("表にある色 (トークン) の見本から選びます"));
    picked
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
        Kind::Switch => {
            let mut on = super::switch_of(value)?;
            ui.checkbox(&mut on, "").changed().then(|| on.to_string())
        }
        Kind::Text => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Ctrl+Shift+X with a hover text up picks its words; a widget in a window has the window's title in its place.
    #[test]
    fn the_key_picks_a_hover_text_and_windows_have_their_titles() {
        // (the inspector's frame takes the recorded scopes and turns the recording on and off: not while another test counts them)
        let _turn = super::super::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let ctx = egui::Context::default();
        ctx.all_styles_mut(|s| s.interaction.tooltip_delay = 0.0);
        let mut ins = Inspector { open: true, ..Default::default() };
        let button = std::cell::Cell::new(egui::Rect::NOTHING);
        let frame = |ins: &mut Inspector, n: usize, events: Vec<egui::Event>| {
            let input = egui::RawInput { time: Some(n as f64 * 0.1), events, screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0))), ..Default::default() };
            ctx.run_ui(input, |ui| {
                let _ = ins.frame(ui.ctx());
                egui::Window::new("設定").fixed_pos(egui::pos2(50.0, 50.0)).show(ui.ctx(), |ui| {
                    button.set(ui.button("保存").on_hover_text("ファイルに書きます").rect);
                });
                ins.end_frame(ui.ctx());
            })
            .textures_delta
            .clear();
        };
        frame(&mut ins, 0, vec![]);
        let at = button.get().center();
        for n in 1..4 {
            frame(&mut ins, n, vec![egui::Event::PointerMoved(at)]);
        }
        let key = egui::Event::Key { key: egui::Key::X, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::CTRL | egui::Modifiers::SHIFT };
        frame(&mut ins, 4, vec![key]);
        for n in 5..9 {
            frame(&mut ins, n, vec![]);
        }
        let p = ins.picked.clone().expect("picked");
        assert_eq!(p.text.as_deref(), Some("ファイルに書きます"), "{p:?}");
        // the button itself, picked by its place: its window named
        ins.pick_at = Some(at);
        for n in 9..12 {
            frame(&mut ins, n, vec![]);
        }
        let p = ins.picked.clone().expect("picked");
        assert_eq!(p.text.as_deref(), Some("保存"));
        assert!(dom::chain_text(&p.chain).starts_with("window#設定"), "{}", dom::chain_text(&p.chain));
        let sheet = Sheet::parse("window#設定 { color: #ff0000; }");
        let el = El { kind: "window".into(), area: Some(sheet::window_id("設定")), ..Default::default() };
        assert!(sheet.applied(&[el]).contains_key("color"), "the rule finds the window by its title");
    }

    /// The changes made here go back and forth; a drag (changes close together) is one step. Against a file of the test's own.
    #[test]
    fn changes_are_undone_and_redone() {
        let _turn = super::super::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join(format!("ccad_style_undo_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("ui.css");
        std::fs::write(&path, "a { rounding: 1; }").unwrap();
        super::super::set_live_file(path.clone());
        super::super::use_text("a { rounding: 1; }");
        let ctx = egui::Context::default();
        let mut ins = Inspector::default();
        ins.write(&ctx, "a { rounding: 2; }".into());
        ins.write(&ctx, "a { rounding: 3; }".into()); // the same drag
        ins.last_write = None;
        ins.write(&ctx, "a { rounding: 9; }".into());
        let now = || super::super::sheet().text.clone();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "a { rounding: 9; }");
        ins.undo_step(&ctx);
        assert_eq!(now(), "a { rounding: 3; }");
        ins.undo_step(&ctx);
        assert_eq!(now(), "a { rounding: 1; }", "the drag is one step");
        ins.redo_step(&ctx);
        assert_eq!(now(), "a { rounding: 3; }");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "a { rounding: 3; }", "written to the file each time");
        ins.write(&ctx, "a { rounding: 5; }".into());
        assert!(ins.redo.is_empty(), "a new change drops what was undone");
        super::super::forget_live_file();
        super::super::use_text(super::super::BUILT_IN);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The outline's tree: each scope under the one around it (of several drawn with the same chain), an unmarked parent between
    /// them or not.
    #[test]
    fn a_scope_leads_to_the_one_around_it_and_the_ones_in_it() {
        let _turn = super::super::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        dom::RECORD.store(true, std::sync::atomic::Ordering::Relaxed);
        dom::begin_frame();
        let ctx = egui::Context::default();
        ctx.run_ui(egui::RawInput::default(), |ui| {
            for name in ["panel#a", "panel#b"] {
                dom::scope(ui, name, |ui| {
                    for group in ["group#one", "group#two"] {
                        dom::scope(ui, group, |ui| {
                            // (an unmarked parent between: still directly in the group)
                            ui.horizontal(|ui| dom::scope(ui, "button.primary", |ui| ui.button("Go")));
                        });
                    }
                });
            }
        })
        .textures_delta
        .clear();
        dom::RECORD.store(false, std::sync::atomic::Ordering::Relaxed);
        let nodes = dom::begin_frame();
        let parents = tree(&nodes);
        let text = |i: usize| dom::chain_text(&nodes[i].chain);
        let find = |t: &str| (0..nodes.len()).filter(|i| text(*i) == t).collect::<Vec<_>>();
        let b = find("panel#b group#two button.primary")[0];
        let group = parents[b].expect("the group around the button");
        assert_eq!(text(group), "panel#b group#two");
        assert!(nodes[group].rect.contains_rect(nodes[b].rect));
        let panel = parents[group].expect("the panel");
        assert_eq!((text(panel), parents[panel]), ("panel#b".to_string(), None));
        let mut inside: Vec<String> = (0..nodes.len()).filter(|i| parents[*i] == Some(panel)).map(|i| nodes[i].chain.last().unwrap().text()).collect();
        inside.sort();
        assert_eq!(inside, vec!["group#one", "group#two"], "the groups, not the buttons in them");
        assert_eq!((0..nodes.len()).filter(|i| parents[*i] == Some(group)).count(), 1);
        // the outline's row says the scope's own element
        let (kids, ids, on_way) = (vec![vec![]; nodes.len()], vec![egui::Id::NULL; nodes.len()], vec![false; nodes.len()]);
        let view = Outline { nodes: &nodes, parents: &parents, kids: &kids, ids: &ids, titles: &Default::default(), selected: None, on_way: &on_way, reveal: false };
        assert_eq!((view.label(b), view.label(panel)), ("button.primary".to_string(), "panel#b".to_string()));
    }

    /// Every value the sheet knows can be set in the window: in a group of the properties, or by the choice 「形」.
    #[test]
    fn every_property_has_its_row() {
        let rows: Vec<&str> = GROUPS.iter().flat_map(|(_, p)| p.iter().copied()).collect();
        for (p, _, _) in super::super::PROPERTIES {
            assert!(rows.contains(p) || ["collapsible", "display", "as"].contains(p), "{p} is in no group");
        }
        for p in &rows {
            assert!(super::super::PROPERTIES.iter().any(|(n, _, _)| n == p), "{p} is not a property");
            assert_eq!(rows.iter().filter(|x| *x == p).count(), 1, "{p} twice");
        }
    }

    #[test]
    fn the_offered_selectors_go_from_the_element_to_the_whole_chain() {
        let chain: Vec<El> = ["window", "panel#schematic", "section", "button.primary"].iter().map(|s| El::parse(s)).collect();
        assert_eq!(selectors(&chain), vec!["button.primary", "panel#schematic button.primary", "window panel#schematic section button.primary"]);
        let r = |x: f32, y: f32, w: f32| egui::Rect::from_min_size(egui::pos2(x, y), egui::vec2(w, w));
        let node = |rect, chain| dom::Node { chain, rect, layer: egui::LayerId::background(), spacing: dom::Gaps::default(), now: vec![], at: std::panic::Location::caller() };
        let panel = || vec![El::parse("panel#left")];
        let nodes = [node(r(0.0, 0.0, 100.0), panel()), node(r(10.0, 10.0, 20.0), vec![El::parse("panel#left"), El::parse("button.primary")])];
        let width = |pos| under(&nodes, &[], &[], &Default::default(), pos).map(|(rect, _)| rect.width());
        assert_eq!(width(egui::pos2(15.0, 15.0)), Some(20.0), "the innermost");
        assert_eq!(width(egui::pos2(50.0, 50.0)), Some(100.0));
        // an unmarked widget: picked with the panel it is in, whose rules apply to it
        let window = egui::LayerId::new(egui::Order::Middle, egui::Id::new("w"));
        let w = |rect, layer| Widget { rect, layer, kind: "checkbox", name: "チェックボックス: 前回".into(), text: Some("前回".into()) };
        let (rect, p) = under(&nodes, &[w(r(60.0, 60.0, 10.0), egui::LayerId::background())], &[], &Default::default(), egui::pos2(65.0, 65.0)).unwrap();
        assert_eq!((rect.width(), dom::chain_text(&p.chain), dom::chain_text(&p.rules)), (10.0, "panel#left checkbox".to_string(), "panel#left".to_string()));
        assert_eq!(p.widget.map(|(n, _)| n).as_deref(), Some("チェックボックス: 前回"));
        // a window over the panel wins, though larger
        let (rect, _) = under(&nodes, &[w(r(0.0, 0.0, 90.0), window)], &[egui::LayerId::background(), window], &Default::default(), egui::pos2(15.0, 15.0)).unwrap();
        assert_eq!(rect.width(), 90.0);
    }
}
