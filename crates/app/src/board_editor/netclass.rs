//! The "ネットクラス" panel: groups of nets with their own track width, clearance and via, kept in `Board.net_classes`.

use super::*;
use pcb_core::NetClass;

impl BoardEditor {
    /// The layer stack the impedance is worked out from (`Board.stackup`, and the layer table `Board.layer_stack`).
    pub(super) fn panel_stackup(&mut self, ui: &mut egui::Ui) {
        let id = egui::Id::new("board_sec_層構");
        if std::mem::take(&mut self.open_stackup) {
            let mut st = egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, false);
            st.set_open(true);
            st.store(ui.ctx());
        }
        crate::widgets::section_header(ui, id, false, "層構成 (層数・材料)", "基板の層の数と、材料・層の間隔 (誘電率・層の間隔・銅箔)。インピーダンスと熱の地図に使います", |ui| {
            self.layer_count_ui(ui);
            ui.separator();
            let total = self.board.inner_layers as usize + 2;
            let mut on = self.board.layer_stack.is_some();
            if ui
                .checkbox(&mut on, i18n::tr("層ごとに入れる (発注先の積層構成)"))
                .on_hover_text(i18n::tr("銅箔の層ごとの厚さとベタ (基準面) か、層の間の材料 (コア・プリプレグ) ごとの厚さと誘電率を、発注先の積層構成の表のとおりに入れます。内層の配線が上下のベタの真ん中にない (オフセット)、上と下で材料が違う、外層と隣のベタの間が薄い、などがインピーダンスと熱の地図に入ります。入れはじめは、その層数のよくある 1.6 mm の例です"))
                .changed()
            {
                self.checkpoint_once();
                self.board.layer_stack = on.then(|| pcb_core::layerstack::LayerStack::typical(total));
            }
            if self.board.layer_stack.is_some() {
                self.layer_table_ui(ui);
            } else {
                ui.small(i18n::tr("基板の材料と、層の間隔です。配線の太さから特性インピーダンスを求める (電界ソルバ) のに使います。初期値は、ふつうの厚さ 1.6 mm の2層基板の値です。発注先の公式ページにある積層構成 (層の間隔・誘電率・銅箔・レジストの厚さ) に直すと、近づきます"));
            }
            let table = self.board.layer_table().is_some();
            let mut s = self.board.stackup;
            super::fieldview::stackup_fields(ui, &mut s, table);
            let (kind, outer) = self.board.stackup_on(Side::Top);
            let outer = if table { pcb_core::impedance::Stackup { etch_um: s.etch_um, mask_um: s.mask_um, mask_top_um: s.mask_top_um, mask_er: s.mask_er, ..outer } } else { s };
            match super::fieldview::width_for_z(ui.ctx(), &outer, kind, 50.0) {
                Some(Some(w)) => {
                    ui.small(i18n::trf!("この構成で、外層の 50 Ω は、線幅 約 {w:.3} mm です (電界ソルバ)"));
                }
                Some(None) => {
                    ui.small(i18n::tr("この構成では、外層を 50 Ω にできる線幅がありません"));
                }
                None => {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.small(i18n::tr("外層の 50 Ω の線幅を計算しています…"));
                    });
                }
            }
            if ui.button(i18n::tr("断面と電界を見る")).on_hover_text(i18n::tr("配線の断面のまわりの電界を絵で見て、線幅・差動ペア・横の GND からインピーダンス・遅延を求める窓を開きます")).clicked() {
                self.field_view.open = true;
            }
            if !table {
                ui.horizontal(|ui| {
                    if ui.button(i18n::tr("この層数の目安を入れる")).on_hover_text(i18n::tr("2層なら、1.6 mm の基板の裏の銅までの距離 (1.53 mm)。4層以上なら、外層と隣のベタの間が薄い (0.2 mm) 例を入れます。層の間隔は発注先ごとに違うので、あくまで例です。公式ページの値に直してください")).clicked() {
                        s.height = if total > 2 { 0.2 } else { pcb_core::impedance::Stackup::default().height };
                    }
                    if ui.button(i18n::tr("初期値に戻す")).on_hover_text(i18n::tr("ふつうの 1.6 mm・2層基板の値に戻します")).clicked() {
                        s = pcb_core::impedance::Stackup::default();
                    }
                });
            }
            if s != self.board.stackup {
                self.checkpoint_once();
                self.board.stackup = s;
            }
        });
    }

    pub(super) fn panel_net_classes(&mut self, ui: &mut egui::Ui) {
        egui::CollapsingHeader::new(i18n::tr("ネットクラス (線幅・間隔・ビア)")).default_open(false).show(ui, |ui| {
            ui.small(i18n::tr("電源は太く広く、信号は細く、のように、ネットのグループごとに配線のルールを決めます。配線ツールと自動配線は、そのネットをクラスの線幅・ビアで引き、DRC はクラスの間隔を守っているか調べます"));
            let rules = self.board.rules.clone();
            let nets = self.board_nets();
            let mut classes = self.board.net_classes.clone();
            let mut remove = None;
            for (k, c) in classes.iter_mut().enumerate() {
                ui.group(|ui| {
                    ui.horizontal(|ui| {
                        ui.add(egui::TextEdit::singleline(&mut c.name).desired_width(120.0).hint_text(i18n::tr("クラスの名前"))).on_hover_text(i18n::tr("クラスの名前 (例: 電源、信号、高速)"));
                        if ui.small_button(i18n::tr("このクラスを削除")).on_hover_text(i18n::tr("クラスをなくします。配線はそのままで、ネットは基板全体の設定に戻ります")).clicked() {
                            remove = Some(k);
                        }
                    });
                    ui.horizontal_wrapped(|ui| {
                        ui.add(egui::DragValue::new(&mut c.track_width).speed(0.01).range(rules.min_track_width..=5.0).prefix(i18n::tr("線幅 ")).suffix(" mm")).on_hover_text(i18n::tr("このクラスのネットを引く線の太さ。発注先の最小線幅より細くはできません"));
                        ui.add(egui::DragValue::new(&mut c.clearance).speed(0.01).range(rules.min_clearance..=5.0).prefix(i18n::tr("間隔 ")).suffix(" mm")).on_hover_text(i18n::tr("ほかのネットの銅が、このクラスの銅から離れる距離。高電圧や、ノイズを嫌う線は広く。基板全体の最小間隔より狭くはできません"));
                        ui.add(egui::DragValue::new(&mut c.via_diameter).speed(0.05).range(0.3..=3.0).prefix(i18n::tr("ビア径 ")).suffix(" mm")).on_hover_text(i18n::tr("このクラスのビアの外径"));
                        ui.add(egui::DragValue::new(&mut c.via_drill).speed(0.05).range(0.2..=2.0).prefix(i18n::tr("穴 ")).suffix(" mm")).on_hover_text(i18n::tr("このクラスのビアの穴径"));
                    });
                    c.via_drill = c.via_drill.min(c.via_diameter - 0.1).max(0.2);
                    ui.horizontal_wrapped(|ui| {
                        ui.label(i18n::tr("ネット:"));
                        for n in c.nets.clone() {
                            if ui.small_button(format!("{n} ×")).on_hover_text(i18n::tr("このネットをクラスから外します")).clicked() {
                                c.nets.retain(|x| *x != n);
                            }
                        }
                        egui::ComboBox::from_id_salt(("class_add", k)).selected_text(i18n::tr("＋ ネットを足す")).show_ui(ui, |ui| {
                            for n in &nets {
                                if !c.nets.contains(n) && ui.selectable_label(false, n).clicked() {
                                    c.nets.push(n.clone());
                                }
                            }
                        }).response.on_hover_text(i18n::tr("クラスに入れるネットを選びます。1つのネットが入れるクラスは、先に並んだ1つだけです"));
                    });
                });
            }
            if let Some(k) = remove {
                classes.remove(k);
            }
            ui.horizontal(|ui| {
                if ui.button(i18n::tr("クラスを追加")).on_hover_text(i18n::tr("新しい空のクラスを作ります。ネットを足して、線幅・間隔・ビアを決めます")).clicked() {
                    classes.push(NetClass { name: format!("クラス{}", classes.len() + 1), track_width: self.track_width, clearance: rules.min_clearance, via_diameter: self.via_dia, via_drill: self.via_drill, nets: vec![], impedance: None, finish: Default::default(), role: Default::default(), order: None, no_vias: None, layers: vec![], max_length: 0.0, max_vias: 0, max_neck: 0.0, width_exceptions: vec![], rise_ns: None });
                }
                if ui.button(i18n::tr("電源のクラスを作る")).on_hover_text(i18n::tr("GND と、流れる電流を決めたネットを入れた「電源」クラスを作ります (線幅 0.5mm、間隔 0.25mm、ビア 0.8/0.4mm)。値はあとで直せます")).clicked() {
                    let mut ns: Vec<String> = self.board.net_currents.keys().cloned().collect();
                    if nets.iter().any(|n| n == "GND") && !ns.iter().any(|n| n == "GND") {
                        ns.push("GND".into());
                    }
                    ns.retain(|n| !classes.iter().any(|c| c.nets.contains(n)));
                    if ns.is_empty() {
                        self.status = "電源のクラスに入れるネットがありません (GND が無いか、すでに別のクラスにあります)。ネットは、クラスの「ネットを足す」から選べます".into();
                    } else {
                        classes.push(NetClass { name: "電源".into(), nets: ns, track_width: 0.5_f64.max(rules.min_track_width), clearance: 0.25_f64.max(rules.min_clearance), via_diameter: 0.8, via_drill: 0.4, impedance: None, finish: Default::default(), role: Default::default(), order: None, no_vias: None, layers: vec![], max_length: 0.0, max_vias: 0, max_neck: 0.0, width_exceptions: vec![], rise_ns: None });
                    }
                }
            });
            let down = ui.input(|i| i.pointer.any_down());
            self.commit_classes(classes, down);
        }).header_response.on_hover_text(i18n::tr("ネットのグループごとに、線幅・間隔・ビアを決めます (中級者向け)"));
    }
}
