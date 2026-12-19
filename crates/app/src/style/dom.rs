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
    let at = Location::caller();
    let el = El::parse(what);
    let mut chain = chain(ui);
    chain.push(el.clone());
    let sheet = super::sheet();
    let applied = sheet.applied(&chain);
    // the rules of egui's own parents (a window, a scroll area) between the nearest marked one and this: nobody has put theirs in
    // the style yet, so this scope does, before its own (as CSS passes a parent's values down)
    let start = chain[..chain.len() - 1].iter().rposition(|e| e.marked).map_or(0, |i| i + 1);
    let inherited: Vec<_> = (start..chain.len() - 1).map(|i| sheet.applied(&chain[..=i])).filter(|a| !a.is_empty()).collect();
    let info = egui::UiStackInfo::default().with_tag_value(TAG, el);
    let mut gaps = Gaps::default();
    let inner = ui.scope_builder(egui::UiBuilder::new().ui_stack_info(info), |ui| {
        for a in &inherited {
            // (a parent's own frame is not drawn: only its values pass down)
            let _ = super::apply_declarations(ui.style_mut(), a);
        }
        let frame = if applied.is_empty() { None } else { super::apply_declarations(ui.style_mut(), &applied) };
        gaps = Gaps::of(ui);
        match frame {
            Some(f) => f.show(ui, body).inner,
            None => body(ui),
        }
    });
    if RECORD.load(Ordering::Relaxed) {
        NODES.lock().unwrap_or_else(|e| e.into_inner()).push(Node { chain, rect: inner.response.rect, layer: ui.layer_id(), spacing: gaps, at });
    }
    inner.inner
}

/// The chain written as a selector: `panel#schematic section button.primary`.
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
