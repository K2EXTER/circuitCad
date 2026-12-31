//! Rounding and cutting the corners of a drawn shape (a polygon pad, a silk shape, a pour): the boxes and the menu entries the part
//! form (`part_form/padedit.rs`) and the board (`board_editor/zoneedit.rs`) share. The geometry is `pcb_core::shape::Shape::soften`.

use eframe::egui;
use pcb_core::shape::{Shape, Soften};

/// What a button asks for: the picked corner or all of them, how, and the size (mm).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ask {
    pub all: bool,
    pub how: Soften,
    pub size: f64,
}

const NONE_LEFT: &str = "直線どうしの角がありません (円弧のとなりの角は、もう丸めたものとして扱います)";
const NOT_THIS: &str = "この角は変えられません (となりの辺が円弧か、まっすぐです)";

/// The size used last, kept while the program runs.
fn size_id() -> egui::Id {
    egui::Id::new("corner_size")
}

fn size(ui: &egui::Ui) -> f64 {
    ui.data(|d| d.get_temp(size_id())).unwrap_or(0.25)
}

fn can(shapes: &[&Shape], which: Option<usize>) -> bool {
    shapes.iter().any(|s| (*s).clone().soften(which, 0.1, Soften::Cut).is_some())
}

/// The size and the buttons, in a panel. `shapes`: what "all" goes for; `corner`: the picked corner, with the shape it is of.
pub fn row(ui: &mut egui::Ui, shapes: &[&Shape], corner: Option<(&Shape, usize)>) -> Option<Ask> {
    let mut ask = None;
    ui.horizontal_wrapped(|ui| {
        let mut v = size(ui);
        ui.label(i18n::tr("角"));
        let r = ui.add(egui::DragValue::new(&mut v).speed(0.01).range(0.01..=50.0).max_decimals(3).suffix(" mm"));
        if r.on_hover_text(i18n::tr("丸めるときは円弧の半径 (データシートの R0.25 など)、落とすときは角から辺に沿った長さ (C0.5 など) です。辺が短くて入らないときは、入る大きさまで小さくします")).changed() {
            ui.data_mut(|d| d.insert_temp(size_id(), v));
        }
        let mut pair = |ui: &mut egui::Ui, all: bool, why: Option<&'static str>, labels: [&str; 2]| {
            for (how, label, tip) in [(Soften::Round, labels[0], "角を円弧に置き換えます。へこんだ角も丸めます。半径をあとで変えるときは、元に戻してからやり直します"), (Soften::Cut, labels[1], "角をまっすぐ切り落とします。四角の角なら 45° です (1 番ピンの印などに)")] {
                if crate::widgets::unless(ui, why, egui::Button::new(i18n::tr_dyn(label))).on_hover_text(i18n::tr(tip)).clicked() {
                    ask = Some(Ask { all, how, size: v });
                }
            }
        };
        if let Some((s, i)) = corner {
            pair(ui, false, (!can(&[s], Some(i))).then_some(NOT_THIS), ["この角を丸める", "この角を落とす"]);
        }
        pair(ui, true, (!can(shapes, None)).then_some(NONE_LEFT), ["全部の角を丸める", "全部の角を落とす"]);
    });
    ask
}

/// The entries for corner `i` in the menu of a right click, with the size used last.
pub fn menu(ui: &mut egui::Ui, s: &Shape, i: usize) -> Option<Ask> {
    let v = size(ui);
    let why = (!can(&[s], Some(i))).then_some(NOT_THIS);
    let mut ask = None;
    for (how, label) in [(Soften::Round, i18n::trf!("この角を丸める (R {} mm)", v)), (Soften::Cut, i18n::trf!("この角を落とす ({} mm)", v))] {
        if crate::widgets::unless(ui, why, egui::Button::new(label)).on_hover_text(i18n::tr("大きさは、図形を選んだときの「角」の欄で変えます")).clicked() {
            ask = Some(Ask { all: false, how, size: v });
            ui.close();
        }
    }
    ask
}

impl Ask {
    /// Changes `s` as asked (`corner`: the picked one). False when there was nothing to change.
    pub fn apply(&self, s: &mut Shape, corner: Option<usize>) -> bool {
        (self.all || corner.is_some()) && s.soften(corner.filter(|_| !self.all), self.size, self.how).is_some()
    }
}
