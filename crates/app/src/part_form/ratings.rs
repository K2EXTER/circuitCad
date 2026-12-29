//! The ratings of ① as one table of rows that can be added and removed: the items the program reads (the maximum
//! voltage, the thermal resistance ...) and free rows that are only kept as a record.
use super::*;

/// An item of the ratings that the program reads: its row can be added to the table and removed from it, and its
/// value goes to a fixed place of the part (`PartRatings`), so a check or an analysis finds it by what it is, not by
/// the name typed. `used` says what reads it.
pub(super) struct Item {
    pub id: &'static str,
    pub label: &'static str,
    pub tip: &'static str,
    pub example: &'static str,
    pub used: &'static str,
}

pub(super) const ITEMS: &[Item] = &[
    Item { id: "max_v", label: "最大電圧 [V]", tip: "部品にかけてよい最大の電圧。ダイオードなら逆耐圧 (VRRM)、トランジスタなら Vce の最大 (VCEO)、MOSFET なら Vds の最大", example: "例: 40 / 1000", used: "解析の結果がこの値を超えていないかの点検 (定格の点検) に使います" },
    Item { id: "max_i", label: "最大電流 [A]", tip: "流してよい最大の連続電流 (ダイオードなら平均順電流 IF、トランジスタなら Ic の最大)", example: "例: 1 / 200m", used: "解析の結果がこの値を超えていないかの点検 (定格の点検) に使います" },
    Item { id: "max_p", label: "最大電力 [W]", tip: "部品が熱にしてよい最大の電力 (許容損失 Ptot)。周囲温度が高いと下がります。データシートの条件を確認します", example: "例: 0.5 / 625m / 1", used: "解析の結果がこの値を超えていないかの点検 (定格の点検) に使います" },
    Item { id: "max_t", label: "最高温度 [℃]", tip: "部品の中が達してよい最高の温度。半導体は接合部の温度 Tj の最大 (多くは 125〜175 ℃)、抵抗は抵抗体の上限 (チップ抵抗は多くが 155 ℃)。自己発熱の計算のあと、この温度と比べて余裕を出します", example: "例: 150 / 155", used: "自己発熱の計算と、その温度の点検に使います" },
    Item { id: "derate", label: "電力を下げ始める温度 [℃]", tip: "データシートの「定格電力の低減曲線」で、まわりの温度がこれを超えると最大電力が下がり始め、最高温度で 0 になります (チップ抵抗は多くが 70 ℃、トランジスタは 25 ℃)", example: "例: 70 / 25", used: "自己発熱の計算と、その温度の点検に使います" },
    Item { id: "theta_jc", label: "熱抵抗 θjc [K/W]", tip: "接合部 (部品の中) からケース (パッケージの外側、放熱タブ) までの熱抵抗。データシートの「Thermal Resistance, Junction to Case」(RθJC)。基板の銅や放熱板は、ケースから先の熱の道にしか効かないので、自己発熱の計算はこの分を残して銅と放熱板を足します。空けると θ の 1 割ほどの目安", example: "例: 12 (SOT-223) / 3 (TO-220)", used: "放熱板や基板の銅を付けたときの温度の計算に使います" },
    Item { id: "theta_ja", label: "熱抵抗 θja [K/W]", tip: "接合部 (部品の中) から空気までの熱抵抗。データシートの「Thermal Resistance, Junction to Ambient」(RθJA)。最小のパッド (リード部品は空中) で測った値を入れます。自己発熱の計算で、回路図の部品の θ を空にしたとき、この値を使います (基板の銅の効きは、基板から足します)。大きい基板 (JEDEC 2s2p・1 in² の銅) の値は、ここに入れません", example: "例: 200 (TO-92) / 62 (TO-220)", used: "自己発熱の計算と、その温度の点検に使います" },
    Item { id: "load", label: "負荷容量 CL [pF] (水晶)", tip: "水晶のデータシートの「Load Capacitance」(CL)。水晶の部品だけに入れます。ERC が、水晶の両端から GND へのコンデンサ 2 個 (と浮遊容量 約 5pF) がこの値になっているかを見ます", example: "例: 18 / 12 / 8", used: "ERC が、水晶の両端のコンデンサがこの値に合っているかを見ます" },
    Item { id: "ripple", label: "定格リップル電流 [A rms]", tip: "コンデンサに流してよい、交流分の実効値 (データシートの Rated Ripple Current)。mA rms で書いてあるときは 540m のように入れます。最高温度 (105℃ など) での値です", example: "例: 540m / 1.2。データシートの表の、容量と電圧に合う行の値", used: "過渡解析のあと、流れたリップル電流の点検と寿命の見積もりに使います" },
    Item { id: "life", label: "寿命 [時間]", tip: "定格電圧・定格リップル電流・最高温度で使ったときの寿命 (Endurance)。ケースの大きさで違うことがあります (例: 6000 / 10000)", example: "例: 6000 / 10000", used: "過渡解析のあと、流れたリップル電流の点検と寿命の見積もりに使います" },
];

/// The rows of the free part (`item | value | condition`, one a line) as cells. Only the one space beside a `|` is
/// taken off, so a space typed at the end of a cell stays while the next letter is on its way.
pub(super) fn split_rows(text: &str) -> Vec<[String; 3]> {
    text.lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| {
            let mut cells = [String::new(), String::new(), String::new()];
            let parts: Vec<&str> = l.splitn(3, '|').collect();
            for (n, p) in parts.iter().enumerate() {
                let p = if n > 0 { p.strip_prefix(' ').unwrap_or(p) } else { p };
                let p = if n + 1 < parts.len() { p.strip_suffix(' ').unwrap_or(p) } else { p };
                cells[n] = p.to_string();
            }
            cells
        })
        .collect()
}

/// The cells back as the text of the free rows.
pub(super) fn join_rows(rows: &[[String; 3]]) -> String {
    rows.iter().map(|r| format!("{} | {} | {}", r[0], r[1], r[2])).collect::<Vec<_>>().join("\n")
}

impl PartForm {
    /// The text box of an item the program reads.
    fn rt_field(&mut self, id: &str) -> &mut String {
        match id {
            "max_v" => &mut self.rt_v,
            "max_i" => &mut self.rt_i,
            "max_p" => &mut self.rt_p,
            "max_t" => &mut self.rt_t,
            "derate" => &mut self.rt_derate,
            "theta_jc" => &mut self.rt_jc,
            "theta_ja" => &mut self.rt_ja,
            "load" => &mut self.rt_load,
            "ripple" => &mut self.rt_ripple,
            _ => &mut self.rt_life_h,
        }
    }

    /// The text in the box of an item.
    pub(super) fn rt_text(&self, id: &str) -> &str {
        match id {
            "max_v" => &self.rt_v,
            "max_i" => &self.rt_i,
            "max_p" => &self.rt_p,
            "max_t" => &self.rt_t,
            "derate" => &self.rt_derate,
            "theta_jc" => &self.rt_jc,
            "theta_ja" => &self.rt_ja,
            "load" => &self.rt_load,
            "ripple" => &self.rt_ripple,
            _ => &self.rt_life_h,
        }
    }

    /// The items a part of this kind starts with: the ones its data sheet has and the checks use (a resistor has no
    /// maximum current, a connector no thermal resistance).
    pub(super) fn rt_defaults(&self) -> &'static [&'static str] {
        let glyph = self.glyph_now();
        // (the list the kind settles, before the screen has copied it into `rt_kind`)
        let list = CHECKLISTS[self.checklist_for_type().unwrap_or(self.rt_kind).min(CHECKLISTS.len() - 1)].0;
        match self.ptype {
            None => &["max_v", "max_i", "max_p", "max_t"],
            Some(PartType::Ic) if glyph == "crystal" => &["load"],
            Some(PartType::Ic) if list.starts_with("レギュレータ") => &["max_v", "max_i", "max_t", "theta_jc", "theta_ja"],
            Some(PartType::Ic) if list.starts_with("オペアンプ") => &["max_v", "max_t"],
            Some(PartType::Ic) => &["max_v", "max_p", "max_t"],
            Some(PartType::Transistor) => &["max_v", "max_i", "max_p", "max_t", "theta_ja"],
            Some(PartType::Diode) if glyph == "zener" => &["max_i", "max_p", "max_t"],
            Some(PartType::Diode) => &["max_v", "max_i", "max_t"],
            Some(PartType::Capacitor) if self.pas_polar => &["max_v", "max_t", "ripple", "life"],
            Some(PartType::Capacitor) => &["max_v", "max_t"],
            Some(PartType::Resistor) => &["max_v", "max_p", "max_t", "derate"],
            Some(PartType::Inductor) => &["max_i", "max_t"],
            Some(PartType::Connector) => &["max_v", "max_i"],
        }
    }

    /// Whether the row of an item is in the table: it holds a value, it was added, or the kind of part starts with it
    /// and it was not removed.
    pub(super) fn rt_shows(&self, id: &'static str) -> bool {
        let filled = !self.rt_text(id).trim().is_empty();
        filled || self.rt_added.contains(&id) || (self.rt_defaults().contains(&id) && !self.rt_removed.contains(&id))
    }

    /// Adds the row of an item the program reads.
    pub(super) fn rt_add(&mut self, id: &'static str) {
        self.rt_removed.retain(|r| *r != id);
        if !self.rt_added.contains(&id) {
            self.rt_added.push(id);
        }
    }

    /// Removes the row of an item, with its value.
    pub(super) fn rt_remove(&mut self, id: &'static str) {
        self.rt_field(id).clear();
        self.rt_added.retain(|r| *r != id);
        if !self.rt_removed.contains(&id) {
            self.rt_removed.push(id);
        }
    }

    /// The name of an item as the data sheet of this kind of part calls it (a MOSFET's maximum voltage is VDS).
    pub(super) fn rt_label(&self, it: &Item) -> &'static str {
        let glyph = self.glyph_now();
        let (mos, bjt) = (matches!(glyph.as_str(), "nmos" | "pmos"), matches!(glyph.as_str(), "npn" | "pnp"));
        let zener = glyph == "zener";
        match (it.id, self.ptype) {
            ("max_v", _) if mos => "最大電圧 VDS [V]",
            ("max_v", _) if bjt => "最大電圧 VCEO [V]",
            ("max_v", Some(PartType::Diode)) if !zener => "逆耐圧 VRRM [V]",
            ("max_v", Some(PartType::Capacitor | PartType::Connector)) => "定格電圧 [V]",
            ("max_i", _) if mos => "最大電流 ID [A]",
            ("max_i", _) if bjt => "最大電流 IC [A]",
            ("max_i", Some(PartType::Diode)) if zener => "最大ツェナー電流 IZM [A]",
            ("max_i", Some(PartType::Diode)) => "平均順電流 IF(AV) [A]",
            ("max_i", Some(PartType::Inductor)) => "定格電流 [A]",
            ("max_i", Some(PartType::Connector)) => "定格電流 (1 ピン) [A]",
            ("max_p", _) if mos => "許容損失 PD [W]",
            ("max_p", _) if bjt => "許容損失 Ptot [W]",
            ("max_p", Some(PartType::Resistor)) => "定格電力 [W]",
            ("load", _) if glyph == "crystal" => "負荷容量 CL [pF]",
            _ => it.label,
        }
    }

    /// The ratings as one table: a row for each item the program reads (marked "点検", with what reads it in the
    /// hover text), then the free rows (item, value, condition). "＋ 項目を足す" lists the items not in the table, the
    /// ones worth looking up for this kind of part, and a free row; × removes a row.
    pub(super) fn ratings_table(&mut self, ui: &mut egui::Ui) {
        let mut free = split_rows(&self.rt_rows);
        let (mut changed, mut drop_item, mut drop_row) = (false, None, None);
        let shown: Vec<&Item> = ITEMS.iter().filter(|it| self.rt_shows(it.id)).collect();
        egui::Grid::new("part_ratings_grid").num_columns(5).show(ui, |ui| {
            for it in shown {
                ui.label(i18n::tr(self.rt_label(it))).on_hover_text(i18n::tr(it.tip));
                let r = ui.add(egui::TextEdit::singleline(self.rt_field(it.id)).desired_width(80.0).min_size(egui::vec2(80.0, 0.0))).on_hover_text(i18n::tr(it.example));
                let field = super::origin::Field::rating(it.id);
                if r.changed() {
                    self.by_hand(field);
                }
                ui.horizontal(|ui| {
                    self.origin_mark(ui, field);
                    match it.id {
                    "max_v" => self.pick_button(ui, datasheet_view::Target::MaxV, "PDFから選ぶ"),
                    "max_i" => self.pick_button(ui, datasheet_view::Target::MaxI, "PDFから選ぶ"),
                    "max_p" => self.pick_button(ui, datasheet_view::Target::MaxP, "PDFから選ぶ"),
                    "ripple" => {
                        ui.label(i18n::tr("周波数"));
                        ui.add(egui::TextEdit::singleline(&mut self.rt_ripple_f).desired_width(60.0).min_size(egui::vec2(60.0, 0.0))).on_hover_text(i18n::tr("その値が決められている周波数。データシートの表の見出しにあります (たいてい 100kHz。120Hz のこともあります)"));
                    }
                    "life" => {
                        ui.label(i18n::tr("温度 [℃]"));
                        ui.add(egui::TextEdit::singleline(&mut self.rt_life_t).desired_width(50.0).min_size(egui::vec2(50.0, 0.0))).on_hover_text(i18n::tr("その寿命が決められている温度。最高使用温度 (105 など)"));
                    }
                    _ => {}
                    }
                });
                ui.label(egui::RichText::new(i18n::tr("点検")).small().weak()).on_hover_text(i18n::tr(it.used));
                if ui.small_button("×").on_hover_text(i18n::tr("この行を消します (入れた値も消えます)。「＋ 項目を足す」で戻せます")).clicked() {
                    drop_item = Some(it.id);
                }
                ui.end_row();
            }
            for (n, row) in free.iter_mut().enumerate() {
                ui.push_id(("rt_free", n), |ui| {
                    changed |= ui.add(egui::TextEdit::singleline(&mut row[0]).desired_width(170.0).min_size(egui::vec2(170.0, 0.0)).hint_text(i18n::tr("項目"))).on_hover_text(i18n::tr("データシートの項目の名前 (例: 順方向電圧 Vf)。この行は記録として残り、部品の一覧でポインタを置いたときに出ます")).changed();
                });
                ui.push_id(("rt_free_v", n), |ui| {
                    changed |= ui.add(egui::TextEdit::singleline(&mut row[1]).desired_width(80.0).min_size(egui::vec2(80.0, 0.0)).hint_text(i18n::tr("値"))).on_hover_text(i18n::tr("データシートのまま書き写します (例: 0.9V / 100〜300)。空の行は、まだ調べていない項目として残ります")).changed();
                });
                ui.push_id(("rt_free_c", n), |ui| {
                    changed |= ui.add(egui::TextEdit::singleline(&mut row[2]).desired_width(240.0).min_size(egui::vec2(240.0, 0.0)).hint_text(i18n::tr("条件"))).on_hover_text(i18n::tr("その値の条件 (例: IF = 1A、25 ℃)。※ から後ろは、調べる所のメモです (保存されません)")).changed();
                });
                ui.label("");
                if ui.small_button("×").on_hover_text(i18n::tr("この行を消します")).clicked() {
                    drop_row = Some(n);
                }
                ui.end_row();
            }
        });
        if let Some(id) = drop_item {
            self.rt_remove(id);
        }
        if let Some(n) = drop_row {
            free.remove(n);
            changed = true;
        }
        // the correction of a ripple current by frequency belongs to its row
        if self.rt_shows("ripple") {
            egui::CollapsingHeader::new(i18n::tr("リップル電流の周波数の補正係数")).id_salt("rt_ripple_table").default_open(!self.rt_ripple_table.trim().is_empty()).show(ui, |ui| {
                ui.add(egui::TextEdit::multiline(&mut self.rt_ripple_table).desired_rows(4).desired_width(160.0).hint_text("120 0.55\n1k 0.77\n10k 0.94\n100k 1.0"))
                    .on_hover_text(i18n::tr("リップル電流の定格に掛ける係数の表 (Multiplier for Ripple Current)。低い周波数ほど、流してよい電流が小さくなります。1行に「周波数 係数」"))
                    .on_hover_text(i18n::tr("例: 120 0.55 / 1k 0.77 / 10k 0.94 / 100k 1.0。容量の範囲ごとに表が分かれているときは、この部品の容量の行を入れます。空のときは、周波数によらず定格のままです"));
            })
            .header_response
            .on_hover_text(i18n::tr("入れると、過渡解析の結果に、このコンデンサに流れたリップル電流が定格を超えていないか、推定寿命がどれくらいかが出ます。データシートの「定格リップル電流」「寿命 (耐久性)」「リップル電流の周波数補正係数」の表から写します"));
        }
        let list = CHECKLISTS[self.rt_kind.min(CHECKLISTS.len() - 1)];
        ui.menu_button(i18n::tr("＋ 項目を足す"), |ui| {
            let hidden: Vec<&Item> = ITEMS.iter().filter(|it| !self.rt_shows(it.id)).collect();
            if !hidden.is_empty() {
                ui.label(egui::RichText::new(i18n::tr("点検・解析に使う項目")).small().weak());
            }
            for it in hidden {
                if ui.button(i18n::tr(self.rt_label(it))).on_hover_text(i18n::tr(it.tip)).on_hover_text(i18n::tr(it.used)).clicked() {
                    self.rt_add(it.id);
                    ui.close();
                }
            }
            ui.separator();
            ui.label(egui::RichText::new(i18n::trf!("調べるとよい項目 ({})", i18n::tr(list.0))).small().weak());
            let open: Vec<&(&str, &str)> = list.2.iter().filter(|(name, _)| !free.iter().any(|r| r[0].trim() == i18n::tr(name))).collect();
            for (name, hint) in &open {
                if ui.button(i18n::tr(name)).on_hover_text(i18n::tr(hint)).clicked() {
                    free.push([i18n::tr(name).to_string(), String::new(), format!("※{}", i18n::tr(hint))]);
                    changed = true;
                    ui.close();
                }
            }
            if open.len() > 1 && ui.button(i18n::tr("全部足す")).on_hover_text(i18n::tr("この種類の部品で調べるとよい項目を、全部並べます。データシートを見て値を書き込みます (すでにある行はそのまま)")).clicked() {
                free = split_rows(&merge_checklist(&join_rows(&free), self.rt_kind));
                changed = true;
                ui.close();
            }
            ui.separator();
            if ui.button(i18n::tr("自由な項目 (名前を打つ)")).on_hover_text(i18n::tr("名前・値・条件を自分で打つ行を足します。記録として残りますが、点検や解析には使われません")).clicked() {
                free.push([String::new(), String::new(), String::new()]);
                changed = true;
                ui.close();
            }
        })
        .response
        .on_hover_text(i18n::tr("定格の表に行を足します。「点検」の印のある行は、ソフトが点検や解析に使います。それ以外の行は記録です"));
        if changed {
            // a | typed into a cell would start a new cell
            for cell in free.iter_mut().flatten() {
                if cell.contains('|') {
                    *cell = cell.replace('|', "/");
                }
            }
            self.rt_rows = join_rows(&free);
        }
    }
}
