//! The perfboard's check against the other boards of the project plugged into it (L4): the holes of the connectors that join them make
//! the same pattern on both layouts (`sch_core::stripboard::mate_check`), and "相手に合わせて並べ直す" places this board's connectors to
//! match the other's and lays the rest out round them (`mate_parts`, then the layout round the locked parts).

use super::*;
use sch_core::stripboard::{mate_check, mate_parts, Mate, StripLayout};

impl BreadboardView {
    /// The other board's perfboard layout: as saved with it, else laid out now (once; kept for the next check).
    fn mate_layout(&mut self, library: &std::sync::Arc<Vec<part_lib::PartDef>>, k: usize) -> StripLayout {
        if let Some(l) = &self.mates[k].layout {
            return l.clone();
        }
        let m = &self.mates[k];
        let l = sch_core::perfboard::perf_layout_in(&m.sch, m.opt, &part_lib::hand_board::hand_rooms(&m.sch, library.clone()));
        self.mates[k].layout = Some(l.clone());
        l
    }

    /// The section of the panel: one line per board plugged into this one, its check and the button that fits this board to it.
    pub(super) fn mate_ui(&mut self, ui: &mut egui::Ui, sch: &mut SchEditor, l: &StripLayout) {
        if self.mates.is_empty() {
            return;
        }
        ui.add_space(6.0);
        ui.label(egui::RichText::new(i18n::tr("つないだ基板のコネクタ")).strong()).on_hover_text(i18n::tr(
            "プロジェクトで、この基板とコネクタでつないだ基板 (差し込む小基板など) です。両方のユニバーサル基板の並べ方で、つないだピンの穴が同じ並び (間隔・向き) になっているかを照合します。合っていないと、実物では差せません",
        ));
        for k in 0..self.mates.len() {
            let name = self.mates[k].name.clone();
            let conns: Vec<String> = self.mates[k].links.iter().map(|x| format!("{}↔{}", x.b, x.a)).collect();
            ui.horizontal_wrapped(|ui| {
                ui.label(format!("{name} ({})", conns.join("、")));
                if std::mem::take(&mut self.mate_on_start) | ui.small_button(i18n::tr("照合")).on_hover_text(i18n::tr("この基板と相手の基板の並べ方で、つないだピンの穴の並びを比べます。相手の並べ方が保存されていなければ、相手を自動で並べた形と比べます (少し時間がかかります)")).clicked() {
                    let other = self.mate_layout(&sch.library, k);
                    self.mates[k].found = Some(mate_check(&other, l, &self.mates[k].links));
                }
                if ui
                    .small_button(i18n::tr("相手に合わせて並べ直す"))
                    .on_hover_text(i18n::tr("この基板のコネクタを、相手の基板のコネクタと同じ穴の並びに置いて固定し、ほかの部品をそのまわりに並べ直します (部品を上にして差し込む向き)。元に戻すで戻せます"))
                    .clicked()
                    && self.strip.around.is_none()
                {
                    let other = self.mate_layout(&sch.library, k);
                    match mate_parts(&other, &sch.sch, &self.mates[k].links, 2) {
                        Ok(parts) => {
                            let mut from = l.clone();
                            for p in parts {
                                from.parts.retain(|x| x.refdes != p.refdes);
                                from.locked.insert(p.refdes.clone());
                                from.parts.push(p);
                            }
                            // the boxes put by hand are let go: the connectors decide where things go now
                            from.pinned.clear();
                            self.mates[k].found = None;
                            sch.status = i18n::trf!("「{}」のコネクタに合わせて、コネクタを置いて固定し、ほかを並べ直しています…", name);
                            self.strip_relayout(sch, &from);
                        }
                        Err(e) => sch.status = e,
                    }
                }
            });
            if let Some(m) = &self.mates[k].found {
                let here = i18n::tr("この基板").to_string();
                let line = m.message(&format!("「{name}」"), &here);
                let color = if m.ok() { crate::theme::ok() } else { crate::theme::warn() };
                ui.colored_label(color, if m.ok() { format!("✔ {line}") } else { line });
                if matches!(m, Mate::Differs { .. } | Mate::Flipped { .. }) {
                    ui.small(i18n::tr("「相手に合わせて並べ直す」で、この基板のコネクタを相手と同じ並びにできます"));
                }
            }
        }
    }
}

/// The way a part goes onto a board built by hand (L12), as a box to choose from: 自動 (from the footprint) and the choices that fit
/// the part (`MountChoice::fits`). Shown only in the prototype panel's list of parts, beside the part's holes (not in the schematic's
/// properties: it is about the board built by hand, and its result is seen there).
pub fn mount_choice_ui(ui: &mut egui::Ui, c: &mut sch_core::Component, id: impl std::hash::Hash + std::fmt::Debug) {
    use sch_core::mount::{mount_of, MountChoice};
    let leads = c.pins().len();
    let fits: Vec<MountChoice> = MountChoice::ALL.into_iter().filter(|m| m.fits(c, leads)).collect();
    let auto = mount_of(c, leads).describe();
    // an adapter board with the pad of each pin can be chosen for any part of three pins or more: a SOT-23 on a DIP 6 one, and also a
    // part whose footprint says otherwise (a regulator on a board of its own, a SOP bought for a DIP footprint)
    let on_adapter = leads >= 3;
    // a part with nothing to choose (two leads straight in already, no other way) shows nothing
    if !on_adapter && c.mount.is_none() && c.adapter.is_none() && auto.is_empty() && fits.iter().all(|m| *m == MountChoice::Direct) {
        return;
    }
    // a word for the automatic way (the sentence in the hover text: a long one in the box widened the left panel)
    use sch_core::mount::Mount;
    let short = match mount_of(c, leads) {
        Mount::Direct => "そのまま",
        Mount::Socket { .. } => "ソケット",
        Mount::Leaded => "リード部品",
        Mount::Wired => "リード線",
        Mount::Adapter { .. } => "変換基板",
        Mount::Module { .. } => "ピンヘッダ",
        Mount::Back { .. } => "裏のランド",
    };
    let auto_label = i18n::trf!("自動 ({})", i18n::tr(short));
    let auto_tip = if auto.is_empty() { i18n::tr("フットプリントから: そのまま差します").to_string() } else { i18n::trf!("フットプリントから: {}", i18n::tr_dyn(&auto)) };
    let adapter_label = i18n::tr("変換基板 (パッドを指定)");
    let shown = match (&c.adapter, c.mount) {
        (Some(_), _) => adapter_label.to_string(),
        (None, None) => auto_label.clone(),
        (None, Some(m)) => i18n::tr(m.label()).to_string(),
    };
    let salt = format!("{id:?}");
    egui::ComboBox::from_id_salt(&salt).selected_text(shown).width(180.0).show_ui(ui, |ui| {
        if ui.selectable_label(c.mount.is_none() && c.adapter.is_none(), auto_label).on_hover_text(&auto_tip).clicked() {
            c.mount = None;
            c.adapter = None;
        }
        for m in &fits {
            let tip = match m {
                MountChoice::Direct => "ソケットや変換基板を使わず、部品をそのまま基板にはんだ付けします",
                MountChoice::Leaded => "チップ部品の代わりに、同じ値のリード部品を買って差します (購入リストにも出ます)",
                MountChoice::Wired => "チップ部品の両端にリード線 (すずめっき線) をはんだ付けし、リード部品のように 2 つの穴に差します。部品表はチップ部品のままです",
                MountChoice::Lands => "チップ部品を裏 (はんだの面) で、隣り合う 2 つの穴のランドにまたがせて直接はんだ付けします (1206・0805)",
            };
            if ui.selectable_label(c.adapter.is_none() && c.mount == Some(*m), i18n::tr(m.label())).on_hover_text(i18n::tr(tip)).clicked() {
                c.mount = Some(*m);
                c.adapter = None;
            }
        }
        if (on_adapter || c.adapter.is_some())
            && ui
                .selectable_label(c.adapter.is_some(), adapter_label)
                .on_hover_text(i18n::tr("変換基板のピン数・列の間隔と、部品のピンが載るパッドの番号を指定します (例: SOT-23 を SOT-23-6 → DIP 6 の変換基板のパッド 1・3・5 に)。ピンの無いパッドは空きのピンとして穴を使います"))
                .clicked()
            && c.adapter.is_none()
        {
            let pins = (leads as u16 + leads as u16 % 2).max(2);
            c.adapter = Some(sch_core::mount::AdapterSpec { pins, width: 3, pads: vec![] });
            c.mount = None;
        }
    }).response.on_hover_text(i18n::tr("試作 (ブレッドボード・ストリップ基板・ユニバーサル基板) で、この部品をどう付けるか。自動はフットプリントから決めます (DIP の IC はソケット、SOP は変換基板、チップ部品は同じ値のリード部品)。組み立て表と買う物の一覧に出ます"));
    adapter_ui(ui, c, leads, &salt);
}

/// The adapter board chosen with its pads (`Component::adapter`): its pins, its rows apart and the pad of each pin, and why it does
/// not fit when it does not.
fn adapter_ui(ui: &mut egui::Ui, c: &mut sch_core::Component, leads: usize, salt: &str) {
    let Some(a) = c.adapter.as_mut() else { return };
    ui.horizontal(|ui| {
        let mut two_rows = a.width > 0;
        ui.add(egui::DragValue::new(&mut a.pins).range(2..=64).prefix(i18n::tr("ピン ").to_string())).on_hover_text(i18n::tr("変換基板のピン数 (DIP 6 なら 6)"));
        if ui.checkbox(&mut two_rows, i18n::tr("2 列")).on_hover_text(i18n::tr("ピンが 2 列 (DIP) の変換基板。外すと 1 列 (SIP)")).changed() {
            a.width = if two_rows { 3 } else { 0 };
        }
        if a.width > 0 {
            ui.add(egui::DragValue::new(&mut a.width).range(1..=20).suffix(i18n::tr(" 穴").to_string())).on_hover_text(i18n::tr("2 列の間の穴の数 (2 = 0.2 インチ幅、3 = 0.3 インチ幅)"));
        }
    });
    // the pads as typed (kept apart so that "1,3," can be typed on the way to "1,3,5")
    let id = egui::Id::new(("adapter_pads", salt));
    let joined = a.pads.iter().map(|p| p.to_string()).collect::<Vec<_>>().join(",");
    let mut text: String = ui.data_mut(|d| d.get_temp::<(String, String)>(id)).filter(|(was, _)| *was == joined).map_or(joined.clone(), |(_, t)| t);
    let r = ui
        .add(egui::TextEdit::singleline(&mut text).hint_text(i18n::tr("パッド (例 1,3,5)")).desired_width(120.0))
        .on_hover_text(i18n::tr("部品のピン 1 から順に、載るパッドの番号をカンマで区切って書きます (パッドの番号は DIP と同じで、1 列目を下へ、2 列目を上へ)。空ならピン n をパッド n に"));
    if r.changed() {
        let parsed: Option<Vec<u16>> = text.split(',').map(str::trim).filter(|t| !t.is_empty()).map(|t| t.parse().ok()).collect();
        if let Some(p) = parsed {
            a.pads = p;
        }
    }
    let joined = a.pads.iter().map(|p| p.to_string()).collect::<Vec<_>>().join(",");
    ui.data_mut(|d| d.insert_temp(id, (joined, text)));
    if let Some(why) = a.problem(leads) {
        ui.small(egui::RichText::new(i18n::trf!("この指定は使えません ({}): 自動の付け方で並べます", i18n::tr_dyn(&why))).color(crate::theme::warn()));
    }
}
