//! The layer table of the "層構成" panel (`Board.layer_stack`, `pcb_core::layerstack`): each copper layer's thickness and whether it is
//! a plane, each insulating layer's kind, thickness and εr, and what a track on each layer then runs over with its 50 Ω width.

use super::*;
use pcb_core::impedance::{Kind, Stackup};
use pcb_core::layerstack::LayerStack;

impl BoardEditor {
    /// The "手で描く" tab with "層構成" unfolded (the launch argument `--stackup`).
    pub(crate) fn open_stackup_section(&mut self) {
        self.panel_tab = PanelTab::Draw;
        self.open_stackup = true;
    }

    pub(super) fn layer_table_ui(&mut self, ui: &mut egui::Ui) {
        let total = self.board.inner_layers as usize + 2;
        let Some(mut t) = self.board.layer_stack.clone() else { return };
        if !t.fits(total) {
            ui.small(i18n::trf!("この表は {} 層のものです。今の {total} 層に合わないので、使っていません", t.copper.len()));
            if ui.button(i18n::trf!("{total} 層の例に作り直す")).on_hover_text(i18n::tr("今の層数の、よくある 1.6 mm の積層構成の例で表を作り直します")).clicked() {
                self.checkpoint_once();
                self.board.layer_stack = Some(LayerStack::typical(total));
            }
            return;
        }
        let layers = self.board.copper_layers();
        let base = self.board.stackup;
        egui::Grid::new("layer_table").num_columns(3).spacing([8.0, 3.0]).striped(true).show(ui, |ui| {
            for (l, side) in layers.iter().enumerate() {
                ui.label(egui::RichText::new(side.label()).strong());
                let c = &mut t.copper[l];
                ui.add(egui::DragValue::new(&mut c.um).speed(0.5).range(5.0..=210.0).suffix(" µm")).on_hover_text(i18n::tr("この層の銅箔の仕上がりの厚さ。1 oz = 35 µm、½ oz = 17.5 µm。外層はめっきを含めた厚さです"));
                ui.checkbox(&mut c.plane, i18n::tr("ベタ")).on_hover_text(i18n::tr("この層は GND や電源のベタ (基準面) です。隣の層の配線は、いちばん近いベタを基準にします。どの層もベタでなければ、隣の銅の層を基準にします"));
                ui.end_row();
                if let Some(d) = t.dielectric.get_mut(l) {
                    ui.horizontal(|ui| {
                        ui.add_space(12.0);
                        egui::ComboBox::from_id_salt(("dielectric_kind", l))
                            .selected_text(if d.prepreg { i18n::tr("プリプレグ") } else { i18n::tr("コア") })
                            .width(84.0)
                            .show_ui(ui, |ui| {
                                ui.selectable_value(&mut d.prepreg, false, i18n::tr("コア"));
                                ui.selectable_value(&mut d.prepreg, true, i18n::tr("プリプレグ"));
                            })
                            .response
                            .on_hover_text(i18n::tr("コアは両面に銅の付いた硬い板、プリプレグはそれを貼り合わせる樹脂のシート。計算ではどちらも材料の厚さと誘電率だけを使います (名前は発注先の表と見比べるため)"));
                    });
                    ui.add(egui::DragValue::new(&mut d.mm).speed(0.002).range(0.025..=3.0).max_decimals(3).suffix(" mm")).on_hover_text(i18n::tr("この材料の層の厚さ (上下の銅の間)。発注先の積層構成の表の値を入れます"));
                    ui.add(egui::DragValue::new(&mut d.er).speed(0.01).range(2.0..=12.0).prefix("εr ")).on_hover_text(i18n::tr("この材料の比誘電率。FR-4 のプリプレグは 4.2〜4.4、コアは 4.5〜4.7 ほどで、周波数で少し下がります"));
                    ui.end_row();
                }
            }
        });
        // what a track on each layer runs over, and its 50 Ω width
        ui.small(i18n::tr("ベタでない層の配線の基準と、50 Ω になる線幅 (電界ソルバ、1 本の配線):"));
        for (l, side) in layers.iter().enumerate() {
            // (a plane is the reference of the others, not a layer for tracks of their own)
            if t.copper[l].plane {
                continue;
            }
            let Some((kind, s)) = t.stackup_for(&base, l) else { continue };
            let w = match super::fieldview::width_for_z(ui.ctx(), &s, kind, 50.0) {
                Some(Some(w)) => format!("{w:.3} mm"),
                Some(None) => i18n::tr("できない").to_string(),
                None => "…".to_string(),
            };
            let text = match kind {
                Kind::Microstrip => i18n::trf!("{}: 外層、ベタまで {:.3} mm → 50 Ω {w}", side.label(), s.height),
                Kind::Stripline => i18n::trf!("{}: 内層、{} → 50 Ω {w}", side.label(), offset_text(&s)),
            };
            ui.small(text).on_hover_text(i18n::tr("外層はいちばん近いベタの上 (マイクロストリップ)、内層は上下のいちばん近いベタの間 (ストリップライン)。間に信号の層があれば、その先のベタまでの距離で、間の材料の誘電率は厚さで平均します。どの層もベタでなければ、隣の銅の層を基準にします"));
        }
        ui.horizontal(|ui| {
            ui.small(i18n::trf!("基板の厚さ {:.3} mm (銅を含む)", t.total_mm())).on_hover_text(i18n::tr("銅箔と材料の層の厚さの合計。発注するときの板厚 (1.6 mm など) と合っているか見てください。熱の地図は、この層の間隔で解きます"));
            if ui.small_button(i18n::tr("例に戻す")).on_hover_text(i18n::tr("この層数の、よくある 1.6 mm の積層構成の例に戻します (外層と隣のベタの間に 0.2 mm のプリプレグ)。発注先ごとに違うので、公式ページの値に直してください")).clicked() {
                t = LayerStack::typical(total);
            }
        });
        if self.board.layer_stack.as_ref() != Some(&t) {
            self.checkpoint_once();
            self.board.layer_stack = Some(t);
        }
    }
}

/// Where an inner layer's track sits between its planes.
fn offset_text(s: &Stackup) -> String {
    let below = s.strip_bottom();
    let above = s.plane_gap - s.copper_um / 1000.0 - below;
    if (below - above).abs() < 0.005 {
        i18n::trf!("上下のベタの真ん中 ({:.3} mm ずつ)", below)
    } else {
        i18n::trf!("ベタまで 上 {above:.3} · 下 {below:.3} mm")
    }
}
