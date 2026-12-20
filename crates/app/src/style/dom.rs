//! The shadow DOM: the code marks a part of the screen with what it is (`scope(ui, "panel#schematic", …)`,
//! `scope(ui, "button.primary", …)`), as a tag on egui's own `Ui` stack. Nothing is kept between frames: while a frame is made, a
//! scope finds its ancestors by walking up the stack, takes the declarations of the sheet that apply (`sheet::Sheet::applied`) into
//! its style (so its children inherit them, as in CSS), and, while the inspector is open, writes down where it is for it.

use super::sheet::El;
use eframe::egui::{self, Rect};
use std::panic::Location;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

/// The tag key on the `Ui` stack.
const TAG: &str = "ccad-style";

/// What the inspector needs of a marked scope drawn this frame.
#[derive(Clone, Debug)]
pub struct Node {
    pub chain: Vec<El>,
    pub rect: Rect,
    pub layer: egui::LayerId,
    /// The gaps inside it, after its rules (`ui.spacing()`): between widgets, inside a button, a widget's height, the indent.
    pub spacing: Gaps,
    /// The values in effect inside it (`style::computed`).
    pub now: Vec<(&'static str, String)>,
    /// Where the code marked it (`file:line`).
    pub at: &'static Location<'static>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Gaps {
    pub item: egui::Vec2,
    pub button: egui::Vec2,
    pub height: f32,
    pub indent: f32,
}

impl Gaps {
    fn of(ui: &egui::Ui) -> Self {
        let s = ui.spacing();
        Self { item: s.item_spacing, button: s.button_padding, height: s.interact_size.y, indent: s.indent }
    }
}

/// Write the scopes down (only while the inspector is open: the list is of no use otherwise).
pub static RECORD: AtomicBool = AtomicBool::new(false);
static NODES: Mutex<Vec<Node>> = Mutex::new(Vec::new());

/// At the start of a frame: the last frame's scopes are kept for the inspector to read, this frame's start empty.
pub fn begin_frame() -> Vec<Node> {
    std::mem::take(&mut *NODES.lock().unwrap_or_else(|e| e.into_inner()))
}

/// What egui's own kinds of `Ui` are called in a selector (the ones without a mark of ours).
fn kind_name(kind: egui::UiKind) -> Option<&'static str> {
    use egui::UiKind as K;
    Some(match kind {
        K::Window => "window",
        K::CentralPanel => "central",
        K::LeftPanel | K::RightPanel | K::TopPanel | K::BottomPanel => "panel",
        K::Modal => "modal",
        K::ScrollArea => "scroll",
        K::Menu | K::Popup => "menu",
        K::Tooltip => "tooltip",
        K::Collapsible => "section",
        _ => return None,
    })
}

/// The chain of `ui`: its marked and named ancestors, the outermost first.
pub fn chain(ui: &egui::Ui) -> Vec<El> {
    let mut out: Vec<El> = ui
        .stack()
        .iter()
        .filter_map(|s| match s.info.tags.get_downcast::<El>(TAG) {
            Some(el) => Some(El { marked: true, ..el.clone() }),
            // a window carries its area (named after its title: `sheet::window_id`), the layer this `Ui` draws on
            None => s.kind().and_then(kind_name).map(|k| El { kind: k.into(), area: (s.kind() == Some(egui::UiKind::Window)).then(|| ui.layer_id().id), ..Default::default() }),
        })
        .collect();
    out.reverse();
    out
}

/// `body` in a child `Ui` marked as `what` (`kind#name.class`): the sheet's declarations for it are in its style, and a
/// `background` draws a frame around it.
#[track_caller]
pub fn scope<R>(ui: &mut egui::Ui, what: &str, body: impl FnOnce(&mut egui::Ui) -> R) -> R {
    scope_at(ui, what, None, None, Location::caller(), body)
}

/// `scope` for a part that has a title and an explanation of its own: the band says the title when the sheet folds the scope without
/// a `title`, and its hover the explanation.
#[track_caller]
pub fn scope_explained<R>(ui: &mut egui::Ui, what: &str, title: &str, hint: &str, body: impl FnOnce(&mut egui::Ui) -> R) -> R {
    scope_at(ui, what, Some(title), Some(hint), Location::caller(), body)
}

/// Would the sheet fold the scope `what` put here (`collapsible: true`)? To ask before the scope: inside a fold the innermost
/// element is the fold's own body (`section`), not the scope.
pub fn folds(ui: &egui::Ui, what: &str) -> bool {
    let mut chain = chain(ui);
    chain.push(El::parse(what));
    let applied = super::sheet().applied(&chain);
    applied.get("collapsible").and_then(|a| super::switch_of(&super::sheet::resolve(&a.value, &super::tokens()))).unwrap_or(false)
}

fn scope_at<R>(ui: &mut egui::Ui, what: &str, own_title: Option<&str>, own_hint: Option<&str>, at: &'static Location<'static>, body: impl FnOnce(&mut egui::Ui) -> R) -> R {
    // `order: N` in the sheet: drawn in the place of another of its parent's ordered scopes (`ordered`)
    match order_of(ui, what) {
        Some(order) => ordered(ui, order, |ui| scope_in(ui, what, own_title, own_hint, at, body)),
        None => scope_in(ui, what, own_title, own_hint, at, body),
    }
}

/// The `order` the sheet gives the scope `what` would be here (only looked up when the sheet orders anything at all).
fn order_of(ui: &egui::Ui, what: &str) -> Option<f32> {
    let sheet = super::sheet();
    if !ui.layout().is_vertical() || !sheet.rules.iter().any(|r| r.decls.iter().any(|d| d.prop == "order")) {
        return None;
    }
    let mut chain = chain(ui);
    chain.push(El::parse(what));
    let applied = sheet.applied(&chain);
    let value = super::sheet::resolve(&applied.get("order")?.value, &super::tokens()).into_owned();
    super::sheet::numbers(&value).first().copied().filter(|x| x.is_finite())
}

/// One ordered scope of a parent, as a pass left it: its `order`, how tall it was, and its own place (the one the code makes
/// for it): where that began and how tall it was made.
#[derive(Clone, Copy, Debug)]
struct Ordered {
    order: f32,
    height: f32,
    top: f32,
    room: f32,
}

/// The ordered scopes of one parent `Ui`: the last pass's (to place this pass's by) and this pass's so far.
#[derive(Clone, Default, Debug)]
struct OrderGroup {
    pass: u64,
    last: Vec<Ordered>,
    now: Vec<Ordered>,
}

/// `body` drawn in the order the sheet asks for, among the ordered scopes of the same parent (a column). egui draws as the code
/// runs, so nothing is moved after the fact: the places stay where the code makes them, and each scope draws itself in the place
/// its rank has. Place k is as tall as the scope shown k-th was in the last pass, so a change of size or order settles one pass
/// later (a repaint is asked for). In the first pass, and while the scopes are not the ones of the last pass, it is drawn in its
/// own place.
fn ordered<R>(ui: &mut egui::Ui, order: f32, body: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let key = egui::Id::new(("style_order", ui.id()));
    let pass = ui.ctx().cumulative_pass_nr();
    let mut group = ui.ctx().data(|d| d.get_temp::<OrderGroup>(key)).unwrap_or_default();
    if group.pass != pass {
        group = OrderGroup { pass, last: std::mem::take(&mut group.now), now: vec![] };
    }
    let k = group.now.len();
    let last = &group.last;
    // the ones of the last pass in the order shown: place k holds `shown[k]`, and this one is in place `rank`
    let mut shown: Vec<usize> = (0..last.len()).collect();
    shown.sort_by(|a, b| last[*a].order.partial_cmp(&last[*b].order).unwrap_or(std::cmp::Ordering::Equal).then(a.cmp(b)));
    let known = last.get(k).is_some_and(|m| m.order == order);
    let rank = shown.iter().position(|i| *i == k).filter(|_| known);
    let here = ui.cursor().min;
    let width = ui.available_width();
    let (r, height, top, room) = match rank {
        Some(rank) => {
            let room = last[shown[k]].height;
            let place = if room > 0.0 { ui.allocate_exact_size(egui::vec2(width, room), egui::Sense::hover()).0 } else { egui::Rect::from_min_size(here, egui::vec2(width, 0.0)) };
            // where the place of its rank begins: an earlier one is made already; a later one will be, after the places between
            // (as tall as what they will hold) and what stood between those in the last pass
            let y = match rank.cmp(&k) {
                std::cmp::Ordering::Less => group.now[rank].top,
                std::cmp::Ordering::Equal => place.top(),
                std::cmp::Ordering::Greater => place.top() + (k..rank).map(|j| last[shown[j]].height + (last[j + 1].top - last[j].top - last[j].room)).sum::<f32>(),
            };
            let rect = egui::Rect::from_min_size(egui::pos2(place.left(), y), egui::vec2(width, ui.max_rect().height().max(room)));
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect));
            let r = body(&mut child);
            let height = child.min_rect().height();
            if (height - last[k].height).abs() > 0.5 {
                ui.ctx().request_repaint();
            }
            (r, height, place.top(), room)
        }
        None => {
            // as the code draws it; measured for the next pass
            let inner = ui.scope(body);
            ui.ctx().request_repaint();
            (inner.inner, inner.response.rect.height(), inner.response.rect.top(), inner.response.rect.height())
        }
    };
    group.now.push(Ordered { order, height, top, room });
    ui.ctx().data_mut(|d| d.insert_temp(key, group));
    r
}

fn scope_in<R>(ui: &mut egui::Ui, what: &str, own_title: Option<&str>, own_hint: Option<&str>, at: &'static Location<'static>, body: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let mut el = El::parse(what);
    // what it is like now, for the rules of a state (`:disabled`; a fold's `:open` and `:closed` come below or from the caller)
    if !ui.is_enabled() {
        el.states.push("disabled".into());
    }
    let mut chain = chain(ui);
    chain.push(el.clone());
    let sheet = super::sheet();
    let first = sheet.applied(&chain);
    // the rules of egui's own parents (a window, a scroll area) between the nearest marked one and this: nobody has put theirs in
    // the style yet, so this scope does, before its own (as CSS passes a parent's values down)
    let start = chain[..chain.len() - 1].iter().rposition(|e| e.marked).map_or(0, |i| i + 1);
    let inherited: Vec<_> = (start..chain.len() - 1).map(|i| sheet.applied(&chain[..=i])).filter(|a| !a.is_empty()).collect();
    let shape = |k: &str| first.get(k).map(|a| super::sheet::resolve(&a.value, &super::tokens()).into_owned());
    let info = egui::UiStackInfo::default().with_tag_value(TAG, el.clone());
    // hidden: the contents still run (the caller wants what they give back), in a child no one sees, taking no room
    if shape("display").is_some_and(|v| v == "none") {
        return hidden(ui, info, body);
    }
    let fold = shape("collapsible").and_then(|v| super::switch_of(&v)).unwrap_or(false);
    let title = shape("title").map(|t| t.trim_matches(['"', '\'']).to_string()).or_else(|| own_title.map(str::to_string)).unwrap_or_else(|| el.name.clone().unwrap_or_else(|| what.to_string()));
    let open = shape("open").and_then(|v| super::switch_of(&v)).unwrap_or(true);
    // a group of scopes that fold as one (`fold-group: "name"`): one state for the name, the band on the first of them drawn
    let group = shape("fold-group").map(|g| g.trim_matches(['"', '\'']).to_string()).filter(|g| !g.is_empty());
    let title = match (&group, shape("title")) {
        (Some(g), None) => g.clone(),
        _ => title,
    };
    let fold_id = match &group {
        Some(g) => egui::Id::new(("style_fold_group", g)),
        None => egui::Id::new(("style_fold", chain_key(&chain), at.file(), at.line())),
    };
    // a later one of the group has no band: it shows while the group's fold is open
    let follows = group.is_some() && !first_of_group(ui.ctx(), fold_id);
    if follows && !egui::collapsing_header::CollapsingState::load(ui.ctx(), fold_id).is_some_and(|s| s.is_open()) {
        return hidden(ui, info, body);
    }
    let fold = (fold || group.is_some()) && !follows;
    // a fold the sheet made is open or closed: its rules for that state apply too (`card:closed { … }`)
    let (applied, info) = if fold {
        let is_open = egui::collapsing_header::CollapsingState::load(ui.ctx(), fold_id).map_or(open, |s| s.is_open());
        el.states.push(if is_open { "open" } else { "closed" }.into());
        *chain.last_mut().expect("just pushed") = el.clone();
        (sheet.applied(&chain), egui::UiStackInfo::default().with_tag_value(TAG, el.clone()))
    } else {
        (first, info)
    };
    let lay = Lay::of(&applied);
    // the room before and after is the parent's (outside the scope's own frame and band)
    if lay.before > 0.0 {
        ui.add_space(lay.before);
    }
    let mut gaps = Gaps::default();
    let mut now = vec![];
    let inner = ui.scope_builder(egui::UiBuilder::new().ui_stack_info(info.clone()), |ui| {
        for a in &inherited {
            // (a parent's own frame is not drawn: only its values pass down)
            let _ = super::apply_declarations(ui.style_mut(), a);
        }
        let frame = if applied.is_empty() { None } else { super::apply_declarations(ui.style_mut(), &applied) };
        gaps = Gaps::of(ui);
        if RECORD.load(Ordering::Relaxed) {
            now = super::computed(ui.style());
        }
        let framed = |ui: &mut egui::Ui, body: Box<dyn FnOnce(&mut egui::Ui) -> R + '_>| match frame {
            Some(f) => f.show(ui, |ui| lay.show(ui, body)).inner,
            None => lay.show(ui, body),
        };
        if !fold {
            return framed(ui, Box::new(body));
        }
        // in a band that opens and closes (the same as the panels' folds); while closed the contents run unseen
        let mut body = Some(body);
        let hint = own_hint.unwrap_or("見た目の表 (ui.css) で開け閉めできるようにした所です");
        let shown = crate::widgets::section_band(ui, fold_id, open, &title, hint, None, false, |ui| framed(ui, Box::new(body.take().expect("once"))));
        match shown {
            Some(r) => r,
            None => hidden(ui, info, body.take().expect("not run")),
        }
    });
    // a scope with nothing in it takes no room: without this it would still put one gap between its neighbours
    let size = inner.response.rect.size();
    if size.x <= 0.0 || size.y <= 0.0 {
        let gap = ui.spacing().item_spacing;
        ui.add_space(if ui.layout().is_horizontal() { -gap.x } else { -gap.y });
    }
    if lay.after > 0.0 {
        ui.add_space(lay.after);
    }
    if RECORD.load(Ordering::Relaxed) {
        NODES.lock().unwrap_or_else(|e| e.into_inner()).push(Node { chain, rect: inner.response.rect, layer: ui.layer_id(), spacing: gaps, now, at });
    }
    inner.inner
}

/// The layout the sheet gives a scope: how wide, which way its contents run, how they line up, and the room before and after.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
struct Lay {
    width: Option<f32>,
    min_width: Option<f32>,
    max_width: Option<f32>,
    /// `direction: row | row-wrap | column`.
    direction: Option<Direction>,
    /// `align: left | center | right` (of a column's contents).
    align: Option<egui::Align>,
    before: f32,
    after: f32,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Direction {
    Row,
    RowWrap,
    Column,
}

impl Lay {
    fn of(applied: &std::collections::HashMap<String, super::sheet::Applied>) -> Self {
        if applied.is_empty() {
            return Self::default();
        }
        let tokens = super::tokens();
        let text = |k: &str| applied.get(k).map(|a| super::sheet::resolve(&a.value, &tokens).trim().to_string());
        let num = |k: &str| text(k).and_then(|v| super::sheet::numbers(&v).first().copied()).filter(|x| x.is_finite() && *x >= 0.0);
        Self {
            width: num("width"),
            min_width: num("min-width"),
            max_width: num("max-width"),
            direction: text("direction").and_then(|v| match v.as_str() {
                "row" => Some(Direction::Row),
                "row-wrap" => Some(Direction::RowWrap),
                "column" => Some(Direction::Column),
                _ => None,
            }),
            align: text("align").and_then(|v| match v.as_str() {
                "left" => Some(egui::Align::Min),
                "center" => Some(egui::Align::Center),
                "right" => Some(egui::Align::Max),
                _ => None,
            }),
            before: num("space-before").unwrap_or(0.0),
            after: num("space-after").unwrap_or(0.0),
        }
    }

    /// `body` in this layout (as the code laid it out when the sheet says nothing).
    fn show<R>(self, ui: &mut egui::Ui, body: Box<dyn FnOnce(&mut egui::Ui) -> R + '_>) -> R {
        if let Some(w) = self.max_width {
            ui.set_max_width(w);
        }
        if let Some(w) = self.width {
            ui.set_width(w);
        }
        if let Some(w) = self.min_width {
            ui.set_min_width(w);
        }
        match (self.direction, self.align) {
            (Some(Direction::Row), _) => ui.horizontal(body).inner,
            (Some(Direction::RowWrap), _) => ui.horizontal_wrapped(body).inner,
            // (lining up is of a column: asking for it alone makes the scope one)
            (_, Some(a)) => ui.with_layout(egui::Layout::top_down(a), body).inner,
            (Some(Direction::Column), None) => ui.vertical(body).inner,
            (None, None) => body(ui),
        }
    }
}

/// Whether this is the first scope of its fold group in this pass (the one that draws the band); the pass is written down.
fn first_of_group(ctx: &egui::Context, id: egui::Id) -> bool {
    let pass = ctx.cumulative_pass_nr();
    let key = id.with("pass");
    ctx.data_mut(|d| {
        let first = d.get_temp::<u64>(key) != Some(pass);
        d.insert_temp(key, pass);
        first
    })
}

/// The contents of a hidden or closed scope, run in a child that is not seen, takes no room and cannot be clicked.
fn hidden<R>(ui: &mut egui::Ui, info: egui::UiStackInfo, body: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let mut child = ui.new_child(egui::UiBuilder::new().ui_stack_info(info).max_rect(ui.available_rect_before_wrap()).invisible());
    body(&mut child)
}

/// The value the style sheet gives the scope this `ui` is in (`dom::scope`'s own rules), with the tokens put in.
pub fn own_value(ui: &egui::Ui, prop: &str) -> Option<String> {
    let sheet = super::sheet();
    let applied = sheet.applied(&chain(ui));
    applied.get(prop).map(|a| super::sheet::resolve(&a.value, &super::tokens()).into_owned())
}

/// The accordion this `ui` is in: the nearest ancestor scope (not the scope itself) the sheet gives `accordion: true`, as an id for
/// the open one of its folds.
pub fn accordion(ui: &egui::Ui) -> Option<egui::Id> {
    let sheet = super::sheet();
    if !sheet.rules.iter().any(|r| r.decls.iter().any(|d| d.prop == "accordion")) {
        return None;
    }
    let chain = chain(ui);
    (0..chain.len().saturating_sub(1)).rev().find_map(|i| {
        let a = sheet.applied(&chain[..=i]);
        let on = a.get("accordion").and_then(|v| super::switch_of(&v.value)).unwrap_or(false);
        on.then(|| egui::Id::new(("style_accordion", chain_key(&chain[..=i]))))
    })
}

/// The chain without the states (`:open`), for an id that must stay the same when a state changes.
pub fn chain_key(chain: &[El]) -> String {
    chain.iter().map(El::plain).filter(|t| !t.is_empty()).collect::<Vec<_>>().join(" ")
}

/// The chain written as a selector: `panel#schematic section:open button.primary`.
pub fn chain_text(chain: &[El]) -> String {
    chain.iter().map(El::text).filter(|t| !t.is_empty()).collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A scope inside a marked panel knows the panel, takes the sheet's declarations, and is written down while recording.
    #[test]
    fn a_scope_knows_its_ancestors_and_takes_its_rule() {
        let _turn = super::super::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        super::super::use_text("panel#left button.primary { fill: #123456; }");
        RECORD.store(true, Ordering::Relaxed);
        let ctx = egui::Context::default();
        let mut seen = vec![];
        let mut fill = None;
        ctx.run_ui(egui::RawInput::default(), |ui| {
            scope(ui, "panel#left", |ui| {
                ui.vertical(|ui| {
                    scope(ui, "button.primary", |ui| {
                        seen = chain(ui);
                        fill = Some(ui.visuals().widgets.inactive.bg_fill);
                        ui.button("Go")
                    });
                });
            });
        })
        .textures_delta
        .clear();
        RECORD.store(false, Ordering::Relaxed);
        let nodes = begin_frame();
        super::super::use_text(super::super::BUILT_IN);
        assert_eq!(chain_text(&seen), "panel#left button.primary");
        assert_eq!(fill, Some(egui::Color32::from_rgb(0x12, 0x34, 0x56)));
        assert!(nodes.iter().any(|n| chain_text(&n.chain) == "panel#left button.primary" && n.at.file().ends_with("dom.rs")), "{nodes:?}");
    }

    /// A fold the sheet asks for in a row (`heading { collapsible: true; }`, the heading beside its (?) mark) does not stop the
    /// app: egui indents only in a column, so the fold makes one.
    #[test]
    fn a_fold_in_a_row_does_not_crash() {
        let _turn = super::super::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        super::super::use_text("heading { collapsible: true; open: true; }");
        let ctx = egui::Context::default();
        let mut shown = false;
        for _ in 0..2 {
            ctx.run_ui(egui::RawInput::default(), |ui| {
                ui.horizontal(|ui| {
                    scope(ui, "heading", |ui| {
                        ui.label("見出し");
                        shown = true;
                    });
                    ui.label("?");
                });
            })
            .textures_delta
            .clear();
        }
        assert!(shown);
    }

    /// Whether the sheet folds a scope is asked before it: inside the open fold the innermost element is the fold's body
    /// (`section`), so the scope's own `collapsible` is not seen from there (the props' groups drew their title twice).
    #[test]
    fn a_fold_is_known_before_the_scope() {
        let _turn = super::super::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        super::super::use_text("band#props group#shops { collapsible: true; open: true; }");
        let ctx = egui::Context::default();
        let mut got = vec![];
        ctx.run_ui(egui::RawInput::default(), |ui| {
            got.push(folds(ui, "group#shops"));
            scope(ui, "band#props", |ui| {
                got.push(folds(ui, "group#shops"));
                got.push(folds(ui, "group#nc"));
                scope_explained(ui, "group#shops", "T", "tip", |ui| got.push(own_value(ui, "collapsible").is_some()));
            });
        })
        .textures_delta
        .clear();
        assert_eq!(got, vec![false, true, false, false]);
    }

    /// The sheet changes the shape: a scope hidden (its contents unseen, taking no room), folded in a band (closed to begin with),
    /// and folds that close each other in an accordion.
    #[test]
    fn the_sheet_hides_folds_and_makes_accordions() {
        let _turn = super::super::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        super::super::use_text("well { display: none; } card { collapsible: true; title: \"道具\"; open: false; } panel#left { accordion: true; }");
        let ctx = egui::Context::default();
        let run = |f: &mut dyn FnMut(&mut egui::Ui)| ctx.run_ui(egui::RawInput::default(), |ui| f(ui)).textures_delta.clear();
        let (mut seen, mut moved, mut folded) = (None, None, None);
        run(&mut |ui| {
            let top = ui.cursor().top();
            seen = Some(scope(ui, "well", |ui| ui.is_visible()));
            moved = Some(ui.cursor().top() - top);
            folded = Some(scope(ui, "card", |ui| ui.is_visible()));
        });
        assert_eq!((seen, moved), (Some(false), Some(0.0)), "hidden: unseen and no room taken");
        assert_eq!(folded, Some(false), "closed to begin with: the contents unseen");
        let mut open = vec![];
        let mut group = None;
        for n in 0..3 {
            if n == 2 {
                // the second one opened (as by a click on its band)
                ctx.data_mut(|d| d.insert_temp(group.expect("in an accordion"), egui::Id::new("b")));
                let mut b = egui::collapsing_header::CollapsingState::load_with_default_open(&ctx, egui::Id::new("b"), true);
                b.set_open(true);
                b.store(&ctx);
            }
            run(&mut |ui| {
                scope(ui, "panel#left", |ui| {
                    for k in ["a", "b"] {
                        crate::widgets::section_header_marked(ui, egui::Id::new(k), true, k, "", None, false, |_| ());
                    }
                    group = scope(ui, "section", |ui| accordion(ui));
                });
            });
            // (the contents still show while one closes: the fold's own state says)
            open = ["a", "b"].map(|k| egui::collapsing_header::CollapsingState::load(&ctx, egui::Id::new(k)).is_some_and(|s| s.is_open())).to_vec();
            if n == 1 {
                assert_eq!(open, vec![true, false], "both open by default: the first keeps it");
            }
        }
        super::super::use_text(super::super::BUILT_IN);
        assert_eq!(open, vec![false, true], "opening one closes the other");
    }

    /// Scopes that are not parent and child fold as one group: one band on the first, and closing it hides them all.
    #[test]
    fn scopes_of_a_fold_group_open_and_close_together() {
        let _turn = super::super::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        super::super::use_text("group#parts, group#forms { fold-group: \"部品\"; }");
        let ctx = egui::Context::default();
        let id = egui::Id::new(("style_fold_group", "部品".to_string()));
        let mut seen = vec![];
        let mut rooms = (0.0, 0.0);
        // (a second apart: the closing has played out by the last one)
        for n in 0..3 {
            if n == 1 {
                let mut s = egui::collapsing_header::CollapsingState::load(&ctx, id).expect("the band keeps the group's state");
                s.set_open(false);
                s.store(&ctx);
            }
            ctx.run_ui(egui::RawInput { time: Some(n as f64), ..Default::default() }, |ui| {
                let top = ui.cursor().top();
                let a = scope(ui, "group#parts", |ui| ui.is_visible());
                let mid = ui.cursor().top();
                let other = scope(ui, "group#erc", |ui| ui.is_visible());
                let low = ui.cursor().top();
                let b = scope(ui, "group#forms", |ui| ui.is_visible());
                rooms = (mid - top, ui.cursor().top() - low);
                seen.push((a, other, b));
            })
            .textures_delta
            .clear();
        }
        super::super::use_text(super::super::BUILT_IN);
        assert_eq!((seen[0], seen[2]), ((true, true, true), (false, true, false)), "the group's two close together, the one between stays");
        assert!(rooms.0 > 10.0 && rooms.1 == 0.0, "closed: the band stays on the first, nothing where the second was: {rooms:?}");
    }

    /// The sheet turns a bar that chooses and a row of tabs into pull-downs: the caller still gets one response for each choice
    /// (none clicked while the list is closed), and an action row (nothing chosen) stays a row of buttons.
    #[test]
    fn the_sheet_turns_a_choice_bar_and_tabs_into_pull_downs() {
        let _turn = super::super::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let ctx = egui::Context::default();
        let items = [("1 列", None), ("2 列", None), ("3 列", Some("いまは選べません"))];
        let mut seen = vec![];
        for text in ["", "segment, tabs { as: dropdown; }"] {
            super::super::use_text(text);
            ctx.run_ui(egui::RawInput::default(), |ui| {
                ui.set_width(300.0);
                let mut tab = 1;
                let choice = crate::widgets::segment_bar(ui, &items, Some(1));
                let actions = crate::widgets::segment_row(ui, &items);
                crate::widgets::tab_bar(ui, &mut tab, &[(0, "作図", ""), (1, "解析", "")]);
                // (a button of the bar is a third of the row; a response of the closed list is of nothing)
                seen.push((choice.len(), choice[0].rect.is_positive(), actions[0].rect.width().round(), choice.iter().any(|r| r.clicked()), tab));
            })
            .textures_delta
            .clear();
        }
        super::super::use_text(super::super::BUILT_IN);
        assert_eq!(seen, vec![(3, true, 100.0, false, 1), (3, false, 100.0, false, 1)]);
    }

    /// A fold knows whether it is open, a scope whether it can be used: the sheet's rules for the state apply (and stop applying).
    #[test]
    fn a_fold_and_a_disabled_scope_take_the_rules_of_their_state() {
        let _turn = super::super::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        super::super::use_text("section:open { color: #010101; } section:closed { color: #020202; } card { collapsible: true; open: false; } card:closed { color: #030303; } group:disabled { color: #040404; }");
        let ctx = egui::Context::default();
        let mut seen = vec![];
        ctx.run_ui(egui::RawInput::default(), |ui| {
            let colour = |ui: &egui::Ui| ui.visuals().override_text_color.map(|c| c.b());
            for (id, open) in [("a", true), ("b", false)] {
                // (the band is drawn in the section's scope: what its words are coloured with)
                crate::widgets::section_header_marked(ui, egui::Id::new(id), open, id, "", None, false, |_| ());
                seen.push(scope(ui, if open { "section:open" } else { "section:closed" }, |ui| colour(ui)));
            }
            seen.push(scope(ui, "card", |ui| colour(ui)));
            seen.push(scope(ui, "group", |ui| colour(ui)));
            ui.scope(|ui| {
                ui.disable();
                seen.push(scope(ui, "group", |ui| colour(ui)));
            });
            seen.push(scope(ui, "card", |ui| chain(ui).last().map(|e| e.text().len() as u8)));
        })
        .textures_delta
        .clear();
        super::super::use_text(super::super::BUILT_IN);
        assert_eq!(seen, vec![Some(1), Some(2), Some(3), None, Some(4), Some("card:closed".len() as u8)]);
    }

    /// The sheet lays a scope out: its contents in a row or a column, lined up, so wide, with room before and after.
    #[test]
    fn the_sheet_lays_a_scope_out() {
        let _turn = super::super::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        super::super::use_text("group#row { direction: row; } group#col { direction: column; align: right; width: 200; } group#gap { space-before: 10; space-after: 7; } group#narrow { max-width: 50; }");
        let ctx = egui::Context::default();
        let two = |ui: &mut egui::Ui| (ui.label("a").rect, ui.label("b").rect);
        let (mut row, mut col, mut gap, mut narrow) = (None, None, None, None);
        ctx.run_ui(egui::RawInput::default(), |ui| {
            ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
            row = Some(scope(ui, "group#row", two));
            let left = ui.cursor().left();
            col = Some((scope(ui, "group#col", two), left));
            let top = ui.cursor().top();
            let inside = scope(ui, "group#gap", |ui| ui.label("c").rect);
            gap = Some((inside.top() - top, ui.cursor().top() - inside.bottom()));
            narrow = Some(scope(ui, "group#narrow", |ui| ui.available_width()));
        })
        .textures_delta
        .clear();
        super::super::use_text(super::super::BUILT_IN);
        let (a, b) = row.unwrap();
        assert!(a.top() == b.top() && b.left() > a.right(), "side by side: {a:?} {b:?}");
        let ((a, b), left) = col.unwrap();
        assert!(b.top() > a.bottom() && (a.right() - (left + 200.0)).abs() < 0.5 && a.right() == b.right(), "one under the other, at the right edge of 200: {a:?} {b:?}");
        // (the room after: the space-after and the gap to the next)
        assert_eq!(gap, Some((10.0, 7.0 + 4.0)));
        assert_eq!(narrow, Some(50.0));
    }

    /// The sheet's `order` shows a column's scopes in another order: each in the place of its rank, the column as tall as before,
    /// what stands between them where it was.
    #[test]
    fn the_sheet_orders_the_scopes_of_a_column() {
        let _turn = super::super::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let ctx = egui::Context::default();
        let mut runs = vec![];
        for text in ["", "group#a { order: 3; } group#b { order: 1; } group#c { order: 2; }"] {
            super::super::use_text(text);
            // (the second pass with a sheet is the settled one: the first measures)
            for _ in 0..2 {
                let mut tops = vec![];
                ctx.run_ui(egui::RawInput::default(), |ui| {
                    for (name, lines) in [("group#a", 1), ("group#b", 3), ("group#c", 2)] {
                        tops.push(scope(ui, name, |ui| {
                            let top = ui.cursor().top();
                            (0..lines).for_each(|_| drop(ui.label("x")));
                            top
                        }));
                        if name == "group#a" {
                            tops.push(ui.label("between").rect.top());
                        }
                    }
                    tops.push(ui.cursor().top());
                })
                .textures_delta
                .clear();
                runs.push(tops);
            }
        }
        super::super::use_text(super::super::BUILT_IN);
        let (plain, moved) = (&runs[0], &runs[3]);
        let [a, between, b, c, end] = plain[..] else { panic!() };
        let line = (c - b) / 3.0;
        // (what stands between the first place and the second stays there: under the one now shown first, which is taller)
        assert_eq!(moved[4], end, "the column is as tall as before");
        assert!((moved[1] - between - 2.0 * line).abs() < line * 0.5, "the word between, under b's three lines: {moved:?} {plain:?}");
        // shown b (3 lines), c (2), a (1): b where a was, c after the word between and b's place, a last
        assert!((moved[2] - a).abs() < 0.5, "b first: {moved:?} {plain:?}");
        assert!(moved[3] > moved[2] && moved[0] > moved[3], "then c, then a: {moved:?}");
        assert!((end - moved[0] - line).abs() < line * 0.5, "a, one line tall, ends the column: {moved:?} {plain:?}");
    }

    /// A marked scope with nothing in it moves nothing (a panel's group that shows only now and then).
    #[test]
    fn an_empty_scope_takes_no_room() {
        let _turn = super::super::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let ctx = egui::Context::default();
        let mut tops = vec![];
        for marked in [false, true] {
            ctx.run_ui(egui::RawInput::default(), |ui| {
                ui.label("a");
                if marked {
                    scope(ui, "group#props", |_| ());
                }
                tops.push(ui.label("b").rect.top());
            })
            .textures_delta
            .clear();
        }
        assert_eq!(tops[0], tops[1]);
    }

    /// A window's rule (named by its title, not marked in the code) reaches a marked scope inside it, as CSS passes it down.
    #[test]
    fn a_windows_rule_passes_down_to_a_scope_in_it() {
        let _turn = super::super::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        super::super::use_text("window#設定 { fill: #224466; }");
        let ctx = egui::Context::default();
        let mut fill = None;
        ctx.run_ui(egui::RawInput::default(), |ui| {
            egui::Window::new("設定").show(ui.ctx(), |ui| {
                scope(ui, "heading", |ui| fill = Some(ui.visuals().widgets.inactive.bg_fill));
            });
        })
        .textures_delta
        .clear();
        super::super::use_text(super::super::BUILT_IN);
        assert_eq!(fill, Some(egui::Color32::from_rgb(0x22, 0x44, 0x66)));
    }
}
