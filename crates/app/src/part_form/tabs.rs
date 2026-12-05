use super::*;

/// A template that makes the model (and, for some, the pins) from data sheet figures: the name on its button, what it
/// makes and from what, and the symbols it suits ("ic" = a part drawn as a box). The templates do not belong to a kind
/// of part: the ones that suit the symbol are offered first and the rest are in "ほかのひな形" (`quick_ui`).
struct Template {
    id: &'static str,
    label: &'static str,
    tip: &'static str,
    suits: &'static [&'static str],
    /// The preset (`kind.rs` `PRESETS`) whose symbol and pin names the template reads (a MOSFET's G・D・S); "" = any pins.
    needs: &'static str,
}

const TEMPLATES: &[Template] = &[
    Template { id: "passive", label: "コンデンサ・抵抗・コイル", tip: "コンデンサ・抵抗・コイルを、データシートの数値 (値・ESR・ESL・DCR など) から作ります。名前・値・説明・ピン・形も入ります", suits: &["capacitor", "electrolytic", "resistor", "inductor", ""], needs: "" },
    Template { id: "ntc_box", label: "NTC サーミスタ", tip: "温度で抵抗が変わる NTC サーミスタのモデルを、R25 と B 定数から作ります", suits: &["resistor"], needs: "" },
    Template { id: "diode", label: "ダイオード", tip: "ダイオード (整流・スイッチング・ショットキー・LED) のモデルを、データシートの数値から作ります", suits: &["diode", "schottky", "led"], needs: "diode" },
    Template { id: "tvs_box", label: "TVS ダイオード", tip: "サージ・静電気を吸収する TVS ダイオードのモデルを、表の値から作ります", suits: &["tvs", "diode", "schottky", "zener"], needs: "diode" },
    Template { id: "photodiode", label: "フォトダイオード", tip: "フォトダイオードのモデルを、データシートの表の値から作ります", suits: &["photodiode"], needs: "" },
    Template { id: "mosfet", label: "MOSFET", tip: "MOSFET のモデルを、データシートの表の値 (VGS(th)・RDS(on)・容量) から作ります", suits: &["nmos", "pmos"], needs: "nmos" },
    Template { id: "bjt", label: "トランジスタ", tip: "バイポーラトランジスタのモデルを、データシートのグラフの点から作ります", suits: &["npn", "pnp"], needs: "npn" },
    Template { id: "darl_box", label: "ダーリントン", tip: "ダーリントン (TIP120 など、2 個入り) のモデルを、データシートのグラフから作ります", suits: &["npn", "pnp"], needs: "npn" },
    Template { id: "opamp_box", label: "オペアンプ", tip: "オペアンプのモデルを、データシートの表の値 (利得・GBW・スルーレート・オフセットなど) から作ります", suits: &["opamp", "comparator", "ic"], needs: "" },
    Template { id: "reg_box", label: "3 端子レギュレータ", tip: "固定・可変の 3 端子レギュレータ (78xx・LM317・LDO) のモデルを、表の値から作ります", suits: &["regulator", "ic"], needs: "" },
    Template { id: "vref_box", label: "電圧基準", tip: "NR・TEMP ピンつきの電圧基準 (REF50xx など) のモデルを、表の値から作ります", suits: &["regulator", "shunt_reg", "ic"], needs: "" },
    Template { id: "setldo_box", label: "SET ピンの LDO", tip: "SET ピンの電流で出力を決める LDO (LT3045 など) のモデルを、表の値から作ります", suits: &["regulator", "ic"], needs: "" },
    Template { id: "buck_box", label: "降圧 DC-DC", tip: "スイッチ内蔵の降圧 DC-DC (TPS62933 など) のモデルを、表の値から作ります", suits: &["regulator", "ic"], needs: "" },
    Template { id: "opto_box", label: "フォトカプラ", tip: "フォトカプラ (PC817 など) のモデルを、データシートのグラフから作ります", suits: &["ic"], needs: "" },
    Template { id: "relay_box", label: "リレー", tip: "コイル 1 つ・接点 1 つのリレーのモデルを、表の値から作ります", suits: &["ic"], needs: "" },
    Template { id: "xtal_box", label: "水晶・発振子", tip: "水晶・セラミック発振子のモデルを、表の値から作ります (記号の形が「水晶」になります)", suits: &["crystal", "ic"], needs: "" },
    Template { id: "tpl_charger", label: "充電 IC", tip: "リチウムイオン充電 IC の「外から見た動き」のモデルとピンを、データシートの数字から作ります。市販の SPICE モデルが無い IC に使えます", suits: &["ic"], needs: "" },
    Template { id: "tpl_logic", label: "ロジック IC", tip: "入力と、出力ごとの論理式から、ロジック IC (ゲートの組み合わせ) のピンとモデルを作ります。真理値表がその場で出ます", suits: &["ic"], needs: "" },
];

/// What the template of this id makes, for the hover text of a row of "作る部品" ("" = no such template).
pub(super) fn template_tip(id: &str) -> &'static str {
    TEMPLATES.iter().find(|t| t.id == id).map_or("", |t| t.tip)
}

/// The template a new part of this symbol starts with open (the one made for it).
fn template_of(glyph: &str) -> Option<&'static str> {
    Some(match glyph {
        "capacitor" | "electrolytic" | "resistor" | "inductor" => "passive",
        "diode" | "schottky" | "led" => "diode",
        "tvs" => "tvs_box",
        "photodiode" => "photodiode",
        "nmos" | "pmos" => "mosfet",
        "npn" | "pnp" => "bjt",
        "opamp" => "opamp_box",
        "regulator" => "reg_box",
        "crystal" => "xtal_box",
        _ => return None,
    })
}

impl PartForm {
    /// Shows the template of this id (for scripts and screenshots); an unknown id changes nothing.
    pub fn show_template(&mut self, id: &str) {
        if let Some(t) = TEMPLATES.iter().find(|t| t.id == id) {
            self.quick = Some(t.id);
        }
    }

    /// The template in use, one at a time: the row of "作る部品" chose it (`kind.rs` `ROWS`), "変える…" lists all of them
    /// (the ones that suit the part's symbol first) and "閉じる" puts it away. `symbol` is the symbol the part is drawn
    /// with ("ic" for a box of an IC, "" when nothing is known yet).
    fn quick_ui(&mut self, ui: &mut egui::Ui, glyph: &str) {
        // the draft opens the box it filled
        if let Some(id) = self.model_box.take() {
            self.quick = Some(id);
        }
        let symbol = match glyph {
            "" | "box" if self.ptype == Some(PartType::Ic) => "ic",
            g if g.starts_with("gate_") || matches!(g, "ff_d" | "counter" | "shift_reg" | "seg7") => "ic",
            g => g,
        };
        let made = [
            ("opamp_box", self.opamp.result.is_some()),
            ("reg_box", self.reg.result.is_some()),
            ("vref_box", self.vref.result.is_some()),
            ("setldo_box", self.setldo.result.is_some()),
            ("buck_box", self.buck.result.is_some()),
            ("opto_box", self.opto.result.is_some()),
            ("relay_box", self.relay.result.is_some()),
            ("xtal_box", self.xtal.result.is_some()),
            ("tvs_box", self.tvs.result.is_some()),
            ("ntc_box", self.ntc.result.is_some()),
            ("darl_box", self.darl.result.is_some()),
            ("tpl_logic", !self.logic.message.is_empty()),
        ]
        .iter()
        .find(|m| m.1)
        .map(|m| m.0);
        // an opened part keeps its templates shut (its model is made already, and the fields start from an example, not
        // from the part): only a new part's symbol opens one
        let by_shape = template_of(glyph).filter(|_| self.editing().is_none());
        let cur = self.quick.or(made).or(by_shape).filter(|id| !id.is_empty());
        // one row: the template in use, a menu to change it (the ones that suit the symbol first) and a button to put it away
        let mut pick = None;
        ui.horizontal(|ui| {
            crate::widgets::section_heading(ui, "かんたん作成");
            crate::icons::help(ui, "データシートの表やグラフの値を入れると、シミュレーションのモデル (ひな形によってはピンも) を作ります。ひな形は「作る部品」で決まりますが、ここで別のものに変えられます (記号やパッケージはそのまま)。欄の初めの値は例です。ひな形の無い部品は、定格 → ② シミュレーション → ③ ピン → ④ 部品の形 の順に入れます");
            let name = cur.and_then(|id| TEMPLATES.iter().find(|t| t.id == id)).map_or(i18n::tr("なし").to_string(), |t| i18n::tr(t.label).to_string());
            ui.label(i18n::trf!("ひな形: {name}"));
            ui.menu_button(if cur.is_some() { i18n::tr("変える…") } else { i18n::tr("選ぶ…") }, |ui| {
                let (suits, others): (Vec<&Template>, Vec<&Template>) = TEMPLATES.iter().partition(|t| t.suits.contains(&symbol));
                if !suits.is_empty() {
                    ui.label(egui::RichText::new(i18n::tr("いまの記号に合うもの")).small().weak());
                }
                for (n, t) in suits.iter().chain(&others).enumerate() {
                    if n == suits.len() && !suits.is_empty() {
                        ui.separator();
                    }
                    if ui.add(egui::Button::new(i18n::tr(t.label)).selected(cur == Some(t.id))).on_hover_text(i18n::tr(t.tip)).clicked() {
                        pick = Some(t.id);
                        ui.close();
                    }
                }
            })
            .response
            .on_hover_text(i18n::tr("全部のひな形から選びます。ひな形は、記号やパッケージとは別に選べます"));
            if cur.is_some() && ui.button(i18n::tr("閉じる")).on_hover_text(i18n::tr("ひな形の入力欄をしまいます。入れた値は残ります")).clicked() {
                pick = Some("");
            }
        });
        if let Some(id) = pick {
            self.quick = Some(id);
        }
        let Some(t) = cur.and_then(|id| TEMPLATES.iter().find(|t| t.id == id)) else { return };
        // a template that reads the pins by name (a MOSFET's G・D・S) on a part drawn as something else: offer its preset
        if !t.needs.is_empty() && !t.suits.contains(&symbol) {
            let preset = super::kind::PRESETS.iter().find(|p| p.id == t.needs).map_or("", |p| p.label);
            ui.horizontal_wrapped(|ui| {
                ui.colored_label(crate::theme::warn(), i18n::trf!("このひな形は「{preset}」の記号とピンの名前を使います"));
                if ui.button(i18n::trf!("プリセット「{preset}」を入れる")).on_hover_text(i18n::tr("記号・ピン・パッケージ・本体が、そのプリセットの初期値に置き換わります (名前や定格はそのまま)")).clicked() {
                    self.apply_preset(t.needs);
                }
            });
        }
        match t.id {
            "passive" => self.passive_ui(ui),
            "ntc_box" => self.ntc_ui(ui),
            "diode" => self.diode_ui(ui),
            "tvs_box" => self.tvs_ui(ui),
            "photodiode" => self.photodiode_ui(ui),
            "mosfet" => self.mosfet_ui(ui),
            "bjt" => self.bjt_ui(ui),
            "darl_box" => self.darlington_ui(ui),
            "opamp_box" => self.opamp_ui(ui),
            "reg_box" => self.regulator_ui(ui),
            "vref_box" => self.reference_ui(ui),
            "setldo_box" => self.setldo_ui(ui),
            "buck_box" => self.buck_ui(ui),
            "opto_box" => self.opto_ui(ui),
            "relay_box" => self.relay_ui(ui),
            "xtal_box" if glyph == "crystal" => self.crystal_ui(ui),
            "xtal_box" => {
                if ui.button(i18n::tr("記号を水晶にして始める")).on_hover_text(i18n::tr("記号の形を水晶にし、ピンを X1・GND・X2・GND の 4 つにします (2 端子のものは、③ ピンで 2 つに)。入力欄がここに出ます")).clicked() {
                    self.glyph = "crystal".into();
                    self.prefix = "Y".into();
                    self.pins_text = "1 X1\n2 GND\n3 X2\n4 GND".into();
                }
            }
            "tpl_charger" => self.template_ui(ui),
            "tpl_logic" => self.logic_ui(ui),
            _ => {}
        }
    }

    /// The ① basic information tab. What is offered depends on the kind chosen at the top: a capacitor, resistor or
    /// coil can start from its data sheet numbers (below the name fields, which that fills in), an IC may start from
    /// the charger template, and the other kinds just get the fields.
    pub(super) fn tab_basic(&mut self, ui: &mut egui::Ui) {
        self.kind_bar(ui);
        // a little air under the kind bars, no line (the tab row's line is just above)
        if self.editing().is_none() {
            ui.add_space(6.0);
        }
        let glyph = self.glyph_now();
        let glyph = glyph.as_str();
        let passive = matches!(self.ptype, Some(PartType::Capacitor | PartType::Resistor | PartType::Inductor));
        let diode = self.ptype == Some(PartType::Diode) && glyph != "zener";
        let editing = self.editing().is_some();
        if !editing && passive {
            crate::icons::help_small(ui, "名前・値・説明は自動で入ります", "下の「部品を作る」を押すと、名前・値・説明が自動で入ります。直してもかまいません");
        } else if !editing && diode {
            crate::icons::help_small(ui, "部品名はモデルの名前にも使います", "部品名は、モデルの名前にも使います。先に入れてください (例: 1N4007)");
        }
        // the fields take the width of the column (the label column is about 150 px), not egui's narrow default
        ui.spacing_mut().text_edit_width = (ui.available_width() - 260.0).clamp(240.0, 420.0);
        egui::Grid::new("part_basic").num_columns(2).show(ui, |ui| {
            if self.ptype == Some(PartType::Capacitor) {
                // how to name a capacitor sits on the name it is about (it was a line of its own under the kind buttons)
                crate::icons::help_label(ui, "部品名", "名前は、種類の頭文字から始めると、部品一覧の「コンデンサ」の木で種類ごとに分かれます (電解 CE_ / タンタル CT_ / フィルム CF_)。値は「① 基本」のかんたん作成で入れます");
            } else {
                ui.label(i18n::tr("部品名"));
            }
            ui.horizontal(|ui| {
                ui.text_edit_singleline(&mut self.name).on_hover_text(i18n::tr("部品の名前 (例: LM358、2N3904)。部品の一覧や回路図の値に出ます"));
                self.pick_button(ui, datasheet_view::Target::Name, "PDFから選ぶ");
            });
            ui.end_row();
            ui.label(i18n::tr("カテゴリ"));
            ui.text_edit_singleline(&mut self.category).on_hover_text(i18n::tr("一覧のグループ名 (例: オペアンプ、トランジスタ)"));
            ui.end_row();
            ui.label(i18n::tr("部品番号の頭文字"));
            ui.text_edit_singleline(&mut self.prefix).on_hover_text(i18n::tr("回路図で付く部品番号の頭文字。IC は U、トランジスタは Q、抵抗は R、ダイオードは D"));
            ui.end_row();
            ui.label(i18n::tr("値 (省略で部品名)"));
            ui.text_edit_singleline(&mut self.value).on_hover_text(i18n::tr("回路図に表示する値。空なら部品名が入ります"));
            ui.end_row();
            ui.label(i18n::tr("記号の形"));
            let sym = self.to_def().ok().map(|d| d.symbol());
            glyph_pick::glyph_combo(ui, "part_glyph", &mut self.glyph, sym.as_ref());
            ui.end_row();
            ui.label(i18n::tr("説明"));
            ui.text_edit_singleline(&mut self.description).on_hover_text(i18n::tr("一覧で部品にポインタを置いたときに出る説明"));
            ui.end_row();
            ui.label(i18n::tr("データシートURL"));
            ui.text_edit_singleline(&mut self.datasheet).on_hover_text(i18n::tr("データシート (メーカーの仕様書) の URL。あとで見返すためのメモです"));
            ui.end_row();
        });
        self.sheet_record_ui(ui);
        self.sheet_candidates(ui);
        ui.add_space(6.0);
        self.quick_ui(ui, glyph);
        if !editing && matches!(self.ptype, Some(PartType::Ic | PartType::Transistor | PartType::Diode | PartType::Connector)) {
            self.order_guide(ui, "ひな形を使わないときの順番:");
        }
        // the data sheet's figures come after the name and the easy-make box: the same order for every kind of part
        ui.add_space(8.0);
        ui.separator();
        ui.horizontal(|ui| {
            crate::widgets::section_heading(ui, "データシートの数字 (定格)");
            crate::icons::help(ui, "部品を追加するときは、メーカーのデータシートを開いて調べます。見る表は 2 つです: 「絶対最大定格 (Absolute Maximum Ratings)」 = 超えると壊れる値、「電気的特性 (Electrical Characteristics)」 = 動作中の代表的な値。調べて入れておくと、回路のシミュレーション結果と比べて、超えそうなときに警告できます");
        });
        self.tab_ratings(ui);
    }

    /// "What to fill in next": the order of the tabs as links that open them, in a box (like the sections of ④) so that
    /// it reads as a guide and not as a stray line between the fields (a lone "入力の順番 (?)" was easy to miss).
    fn order_guide(&mut self, ui: &mut egui::Ui, lead: &str) {
        ui.group(|ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                ui.label(i18n::tr_dyn(lead));
                ui.label(i18n::tr("定格 (下)")).on_hover_text(i18n::tr("この画面の下の「データシートの数字 (定格)」です"));
                for (tab, label, tip) in FORM_TABS.iter().skip(1) {
                    ui.label("→");
                    if ui.link(i18n::tr(label)).on_hover_text(i18n::tr(tip)).clicked() {
                        self.tab = *tab;
                    }
                }
                crate::icons::help(ui, "データシートを見ながら、定格 → ② シミュレーション → ③ ピン → ④ 部品の形 の順に入れます。SPICE モデルを ② に貼ると、ピンも自動で入るので、③ では確かめるだけで済みます。タブの名前を押すと、そのタブを開きます");
            });
        });
    }

    /// The data sheet's ratings, the last part of the first tab.
    pub(super) fn tab_ratings(&mut self, ui: &mut egui::Ui) {
            // the kind chosen at the top decides which items to look up; only an IC (op-amp, regulator ...) or no choice
            // at all leaves the question open
            let decided = self.checklist_for_type();
            if let Some(k) = decided {
                self.rt_kind = k;
            }
            ui.horizontal(|ui| {
                if decided.is_some() {
                    ui.label(i18n::trf!("調べる項目: {}", i18n::tr(CHECKLISTS[self.rt_kind.min(CHECKLISTS.len() - 1)].0))).on_hover_text(i18n::tr("上で選んだ部品の種類に合わせた項目です。変えるときは、いちばん上の「部品の種類」を選び直します"));
                } else {
                    ui.label(if self.ptype == Some(PartType::Ic) { i18n::tr("どの IC?") } else { i18n::tr("部品の種類") });
                    egui::ComboBox::from_id_salt("rt_kind").selected_text(i18n::tr(CHECKLISTS[self.rt_kind.min(CHECKLISTS.len() - 1)].0)).show_ui(ui, |ui| {
                        for (k, (name, _, _)) in CHECKLISTS.iter().enumerate() {
                            // an IC is a regulator, an op-amp or something else; the diode and transistor lists belong to their own kinds
                            if self.ptype == Some(PartType::Ic) && !["レギュレータ", "オペアンプ", "そのほか"].iter().any(|h| name.starts_with(h)) {
                                continue;
                            }
                            ui.selectable_value(&mut self.rt_kind, k, i18n::tr(name));
                        }
                    }).response.on_hover_text(i18n::tr("選ぶと、その種類で調べるとよい項目が出ます"));
                }
            if ui.button(i18n::tr("チェックリストを入れる")).on_hover_text(i18n::tr("下の「そのほかの情報」に、調べる項目を並べます。データシートを見て、値を書き込んでください (すでに書いた行は、そのまま残ります)")).clicked() {
                self.rt_rows = merge_checklist(&self.rt_rows, self.rt_kind);
            }
            });
            ui.label(egui::RichText::new(i18n::tr(CHECKLISTS[self.rt_kind.min(CHECKLISTS.len() - 1)].1)).weak());
            egui::Grid::new("part_ratings_grid").num_columns(3).show(ui, |ui| {
                ui.label(i18n::tr("最大電圧 [V]")).on_hover_text(i18n::tr("部品にかけてよい最大の電圧。ダイオードなら逆耐圧 (VRRM)、トランジスタなら Vce の最大 (VCEO)、MOSFET なら Vds の最大"));
                ui.add(egui::TextEdit::singleline(&mut self.rt_v).desired_width(80.0).min_size(egui::vec2(80.0, 0.0))).on_hover_text(i18n::tr("例: 40 / 1000"));
                self.pick_button(ui, datasheet_view::Target::MaxV, "PDFから選ぶ");
                ui.end_row();
                ui.label(i18n::tr("最大電流 [A]")).on_hover_text(i18n::tr("流してよい最大の連続電流 (ダイオードなら平均順電流 IF、トランジスタなら Ic の最大)"));
                ui.add(egui::TextEdit::singleline(&mut self.rt_i).desired_width(80.0).min_size(egui::vec2(80.0, 0.0))).on_hover_text(i18n::tr("例: 1 / 200m"));
                self.pick_button(ui, datasheet_view::Target::MaxI, "PDFから選ぶ");
                ui.end_row();
                ui.label(i18n::tr("最大電力 [W]")).on_hover_text(i18n::tr("部品が熱にしてよい最大の電力 (許容損失 Ptot)。周囲温度が高いと下がります。データシートの条件を確認します"));
                ui.add(egui::TextEdit::singleline(&mut self.rt_p).desired_width(80.0).min_size(egui::vec2(80.0, 0.0))).on_hover_text(i18n::tr("例: 0.5 / 625m / 1"));
                self.pick_button(ui, datasheet_view::Target::MaxP, "PDFから選ぶ");
                ui.end_row();
                ui.label(i18n::tr("最高温度 [℃]")).on_hover_text(i18n::tr("部品の中が達してよい最高の温度。半導体は接合部の温度 Tj の最大 (多くは 125〜175 ℃)、抵抗は抵抗体の上限 (チップ抵抗は多くが 155 ℃)。自己発熱の計算のあと、この温度と比べて余裕を出します"));
                ui.add(egui::TextEdit::singleline(&mut self.rt_t).desired_width(80.0).min_size(egui::vec2(80.0, 0.0))).on_hover_text(i18n::tr("例: 150 / 155"));
                ui.end_row();
                ui.label(i18n::tr("電力を下げ始める温度 [℃]")).on_hover_text(i18n::tr("データシートの「定格電力の低減曲線」で、まわりの温度がこれを超えると最大電力が下がり始め、最高温度で 0 になります (チップ抵抗は多くが 70 ℃、トランジスタは 25 ℃)"));
                ui.add(egui::TextEdit::singleline(&mut self.rt_derate).desired_width(80.0).min_size(egui::vec2(80.0, 0.0))).on_hover_text(i18n::tr("例: 70 / 25"));
                ui.end_row();
                ui.label(i18n::tr("熱抵抗 θjc [K/W]")).on_hover_text(i18n::tr("接合部 (部品の中) からケース (パッケージの外側、放熱タブ) までの熱抵抗。データシートの「Thermal Resistance, Junction to Case」(RθJC)。基板の銅や放熱板は、ケースから先の熱の道にしか効かないので、自己発熱の計算はこの分を残して銅と放熱板を足します。空けると θ の 1 割ほどの目安"));
                ui.add(egui::TextEdit::singleline(&mut self.rt_jc).desired_width(80.0).min_size(egui::vec2(80.0, 0.0))).on_hover_text(i18n::tr("例: 12 (SOT-223) / 3 (TO-220)"));
                ui.end_row();
                ui.label(i18n::tr("熱抵抗 θja [K/W]")).on_hover_text(i18n::tr("接合部 (部品の中) から空気までの熱抵抗。データシートの「Thermal Resistance, Junction to Ambient」(RθJA)。最小のパッド (リード部品は空中) で測った値を入れます。自己発熱の計算で、回路図の部品の θ を空にしたとき、この値を使います (基板の銅の効きは、基板から足します)。大きい基板 (JEDEC 2s2p・1 in² の銅) の値は、ここに入れません"));
                ui.add(egui::TextEdit::singleline(&mut self.rt_ja).desired_width(80.0).min_size(egui::vec2(80.0, 0.0))).on_hover_text(i18n::tr("例: 200 (TO-92) / 62 (TO-220)"));
                ui.end_row();
                // a crystal's figure: only on a crystal, a part that has it, or a part whose kind is still open
                if self.glyph_now() == "crystal" || !self.rt_load.trim().is_empty() || self.ptype.is_none() {
                ui.label(i18n::tr("負荷容量 CL [pF] (水晶)")).on_hover_text(i18n::tr("水晶のデータシートの「Load Capacitance」(CL)。水晶の部品だけに入れます。ERC が、水晶の両端から GND へのコンデンサ 2 個 (と浮遊容量 約 5pF) がこの値になっているかを見ます"));
                ui.add(egui::TextEdit::singleline(&mut self.rt_load).desired_width(80.0).min_size(egui::vec2(80.0, 0.0))).on_hover_text(i18n::tr("例: 18 / 12 / 8"));
                ui.end_row();
                }
            });
            if self.sheet.has_doc() {
                if ui
                    .button(i18n::tr("PDF の熱の表から読む"))
                    .on_hover_text(i18n::tr("開いているデータシートの熱特性の表 (Thermal Resistance, Junction to Ambient / Case / Lead) と、絶対最大定格の許容損失の低減 (Derate above 25°C 5.0 mW/°C: 1 ÷ 5.0 mW/°C = 200 K/W) から、θja・θjc・電力を下げ始める温度を入れます"))
                    .clicked()
                {
                    self.fill_heat_from_pdf();
                }
                for (ok, line) in &self.rt_heat_msg {
                    ui.label(egui::RichText::new(line).small().color(if *ok { crate::theme::ok() } else { crate::theme::warn() }));
                }
            }
            self.companions_ui(ui);
            self.zth_ui(ui);
            // only where it belongs: an electrolytic / tantalum capacitor, a part that already has such figures, or
            // a part whose kind was not chosen
            let filled = !self.rt_ripple.trim().is_empty() || !self.rt_life_h.trim().is_empty();
            let polar = self.pas_polar || filled;
            if polar || self.ptype.is_none() {
            egui::CollapsingHeader::new(i18n::tr("電解コンデンサの項目 (リップル電流と寿命)")).id_salt("rt_electrolytic").default_open(polar).show(ui, |ui| {
                crate::icons::help_small(ui, "リップル電流・寿命の入れ方", "入れると、過渡解析の結果に、このコンデンサに流れたリップル電流が定格を超えていないか、推定寿命がどれくらいかが出ます。データシートの「定格リップル電流」「寿命 (耐久性)」「リップル電流の周波数補正係数」の表から写します");
                egui::Grid::new("rt_electrolytic_grid").num_columns(2).show(ui, |ui| {
                    ui.label(i18n::tr("定格リップル電流 [A rms]")).on_hover_text(i18n::tr("コンデンサに流してよい、交流分の実効値 (データシートの Rated Ripple Current)。mA rms で書いてあるときは 540m のように入れます。最高温度 (105℃ など) での値です"));
                    ui.horizontal(|ui| {
                        ui.add(egui::TextEdit::singleline(&mut self.rt_ripple).desired_width(80.0).min_size(egui::vec2(80.0, 0.0)).hint_text("540m")).on_hover_text(i18n::tr("例: 540m / 1.2。データシートの表の、容量と電圧に合う行の値"));
                        ui.label(i18n::tr("周波数"));
                        ui.add(egui::TextEdit::singleline(&mut self.rt_ripple_f).desired_width(60.0).min_size(egui::vec2(60.0, 0.0))).on_hover_text(i18n::tr("その値が決められている周波数。データシートの表の見出しにあります (たいてい 100kHz。120Hz のこともあります)"));
                    });
                    ui.end_row();
                    ui.label(i18n::tr("周波数の補正係数")).on_hover_text(i18n::tr("リップル電流の定格に掛ける係数の表 (Multiplier for Ripple Current)。低い周波数ほど、流してよい電流が小さくなります。1行に「周波数 係数」"));
                    ui.add(egui::TextEdit::multiline(&mut self.rt_ripple_table).desired_rows(4).desired_width(160.0).hint_text("120 0.55\n1k 0.77\n10k 0.94\n100k 1.0")).on_hover_text(i18n::tr("例: 120 0.55 / 1k 0.77 / 10k 0.94 / 100k 1.0。容量の範囲ごとに表が分かれているときは、この部品の容量の行を入れます。空のときは、周波数によらず定格のままです"));
                    ui.end_row();
                    ui.label(i18n::tr("寿命 [時間]")).on_hover_text(i18n::tr("定格電圧・定格リップル電流・最高温度で使ったときの寿命 (Endurance)。ケースの大きさで違うことがあります (例: 6000 / 10000)"));
                    ui.horizontal(|ui| {
                        ui.add(egui::TextEdit::singleline(&mut self.rt_life_h).desired_width(80.0).min_size(egui::vec2(80.0, 0.0)).hint_text("6000")).on_hover_text(i18n::tr("例: 6000 / 10000"));
                        ui.label(i18n::tr("温度 [℃]"));
                        ui.add(egui::TextEdit::singleline(&mut self.rt_life_t).desired_width(50.0).min_size(egui::vec2(50.0, 0.0))).on_hover_text(i18n::tr("その寿命が決められている温度。最高使用温度 (105 など)"));
                    });
                    ui.end_row();
                });
            });
            }
            crate::icons::help_label(ui, "そのほかの情報", "そのほかの情報 (1行に1つ。「項目 | 値 | 条件」。値が空の行は、まだ調べていない項目として残ります)");
            ui.add(egui::TextEdit::multiline(&mut self.rt_rows).desired_rows(5).desired_width(f32::INFINITY).hint_text(i18n::tr(example_line(self.rt_kind))))
                .on_hover_text(i18n::tr("定格・代表値を、データシートのまま書き写します。条件 (電流や温度) も一緒に書くと、あとで比べやすくなります。部品の一覧でポインタを置いたときに出ます"));
            let (max_given, rows_given, rows_open) = self.ratings_progress();
            let summary = format!("入力済み: 最大定格 {max_given} / 3 項目、そのほかの情報 {rows_given} 行{}", if rows_open > 0 { format!(" (まだ調べていない項目 {rows_open} 行)") } else { String::new() });
            if max_given == 0 && rows_given == 0 {
                ui.colored_label(crate::theme::warn(), i18n::tr("定格がまだ空です")).on_hover_text(i18n::tr("空のまま保存もできますが、定格のチェックと「部品選びのヒント」が使えません。データシートを開いて、調べてみましょう"));
            } else {
                ui.label(i18n::tr_dyn(&summary));
            }
            if self.datasheet.trim().is_empty() && (max_given > 0 || rows_given > 0) {
                ui.colored_label(crate::theme::warn(), i18n::tr("データシートの URL が空です")).on_hover_text(i18n::tr("調べた元を残しておくと、あとで見返せます (上の「データシートURL」)"));
            }
    }

    /// The tab of the simulation model.
    pub(super) fn tab_sim(&mut self, ui: &mut egui::Ui) {
            // where the model of this kind comes from: the easy-make box of ① (diode, capacitor, resistor, coil) or none at
            // all (connector); the tab only had the SPICE box, so a learner who opened it did not know either
            let quick = matches!(self.ptype, Some(PartType::Capacitor | PartType::Resistor | PartType::Inductor))
                || (self.ptype == Some(PartType::Diode) && self.glyph != "zener");
            if quick {
                ui.group(|ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal_wrapped(|ui| {
                        ui.label(i18n::tr("データシートの数値からモデルを作るなら:"));
                        if ui.link(i18n::tr("① 基本 の「かんたん作成」")).on_hover_text(i18n::tr("「① 基本」を開きます")).clicked() {
                            self.tab = FormTab::Basic;
                        }
                        crate::icons::help(ui, "ダイオード・コンデンサ・抵抗・コイルは、「① 基本」の「かんたん作成」にデータシートの数字を入れると、このタブにモデルが入ります。メーカーの SPICE モデルがあるときは、下に貼ります");
                    });
                });
            } else if self.ptype == Some(PartType::Connector) {
                ui.group(|ui| {
                    ui.set_width(ui.available_width());
                    ui.label(i18n::tr("コネクタは、ふつうシミュレーションのモデルが要りません。「なし」のままで保存できます"));
                });
            }
            // M3: every model made in the form against its data sheet
            self.report_ui(ui);
            ui.label(i18n::tr("シミュレーションモデル (部品の特性)"));
            crate::icons::help_small(ui, "SPICE モデルを貼ると自動入力", "メーカーのサイトなどで見つけた SPICE モデル (`.model` / `.subckt`) をそのまま貼ると、種類・名前・ピンを自動で入力します");
            {
                let choices = [SimChoice::None, SimChoice::Model, SimChoice::Subckt];
                let bar = crate::widgets::segment_bar(ui, &[("なし", None), (".model (素子1つ)", None), (".subckt (ICマクロ)", None)], choices.iter().position(|c| *c == self.sim));
                bar[0].clone().on_hover_text(i18n::tr("シミュレーションしない部品にします (基板づくりだけに使う部品)"));
                bar[1].clone().on_hover_text(i18n::tr("ダイオードやトランジスタなどの 1 素子を `.model` 文で書いたモデル"));
                bar[2].clone().on_hover_text(i18n::tr("IC の中身を、複数の素子の組み合わせ (`.subckt`) で書いたモデル"));
                for (n, c) in choices.iter().enumerate() {
                    if bar[n].clicked() {
                        self.sim = *c;
                    }
                }
            }
            let mut autofill = false;
            let pasted = ui.add(
                egui::TextEdit::multiline(&mut self.sim_text)
                    .desired_rows(if self.sim == SimChoice::None { 3 } else { 5 })
                    .desired_width(f32::INFINITY)
                    .font(egui::TextStyle::Monospace)
                    // the example matches the kind chosen on ① (a diode's .model was shown for a transistor too)
                    .hint_text(i18n::tr(match self.ptype {
                        Some(PartType::Transistor) => "ここに SPICE モデルを貼る: .model Q1 NPN(BF=100)  /  .model M1 VDMOS(VTO=2)",
                        Some(PartType::Ic) => "ここに SPICE モデルを貼る: .subckt NAME IN+ IN- VCC VEE OUT ... .ends",
                        _ => "ここに SPICE モデルを貼る: .model D1 D(IS=1n)  /  .subckt NAME 1 2 3 ... .ends",
                    })),
            ).on_hover_text(i18n::tr("貼り付けると、モデルの種類・名前・端子からフォームを自動で埋めます。ピン表を自分で書いてあるときは、その名前 (A K / C B E など) に合わせて対応づけます"));
            // a paste into an empty model box fills the form right away
            if pasted.changed() && self.sim == SimChoice::None && !self.sim_text.trim().is_empty() {
                autofill = true;
            }
            let bar = crate::widgets::segment_row(ui, &[("自動入力", None), ("試し読み", None), ("ファイルを読む…", None)]);
            bar[0].clone().on_hover_text(i18n::tr("貼ったモデルから自動入力: 上の SPICE 文を読んで、種類・モデル名・素子記号・ピン表・ノード順を入力します。何度押しても大丈夫です"));
            bar[1].clone().on_hover_text(i18n::tr("このモデルをシミュレータに読ませて、動くかを保存の前に確かめます。読めない書き方があれば、直し方を出します"));
            bar[2].clone().on_hover_text(i18n::tr("SPICEファイルを読む: メーカーからダウンロードした .lib / .mod / .sub / .cir / .txt のファイルを読み込み、上の欄に入れて自動入力します"));
            if bar[0].clicked() {
                autofill = true;
            }
            if bar[1].clicked() {
                self.trial_message = Some(self.trial_read());
            }
            if bar[2].clicked()
                && let Some(p) = rfd::FileDialog::new().add_filter("SPICE モデル", &["lib", "mod", "sub", "cir", "spice", "txt", "inc"]).pick_file()
            {
                match std::fs::read(&p).map(|b| sim_core::decode_spice_text(&b)) {
                    Ok(t) => {
                        self.sim_text = t;
                        autofill = true;
                    }
                    Err(e) => self.spice_message = Some(Err(format!("ファイルを読めませんでした: {e}。読めないときは、テキストエディタで開いて貼り付けてください"))),
                }
            }
            if autofill {
                self.spice_message = Some(self.autofill_from_spice());
                self.trial_message = None;
            }
            match &self.trial_message {
                Some(super::trial::Trial::Ok(m)) => {
                    ui.colored_label(crate::theme::ok(), i18n::tr_dyn(m));
                }
                Some(super::trial::Trial::Warn(m)) => {
                    ui.colored_label(crate::theme::warn(), i18n::tr_dyn(m));
                }
                Some(super::trial::Trial::Err(m)) => {
                    ui.colored_label(crate::theme::error(), i18n::tr_dyn(m));
                }
                None => {}
            }
            match &self.spice_message {
                Some(Ok(m)) => {
                    ui.colored_label(crate::theme::ok(), i18n::tr_dyn(m));
                }
                Some(Err(e)) => {
                    ui.colored_label(crate::theme::error(), i18n::tr_dyn(e));
                }
                None => {}
            }
            if self.sim != SimChoice::None {
                ui.horizontal(|ui| {
                    if self.sim == SimChoice::Model {
                        ui.label(i18n::tr("素子記号"));
                        ui.add(egui::TextEdit::singleline(&mut self.sim_element).desired_width(30.0).min_size(egui::vec2(30.0, 0.0))).on_hover_text(i18n::tr("素子の種類の記号。ダイオード D、バイポーラトランジスタ Q、MOSFET M、スイッチ S"));
                    }
                    ui.label(i18n::tr("モデル名"));
                    ui.add(egui::TextEdit::singleline(&mut self.sim_name).desired_width(120.0).min_size(egui::vec2(120.0, 0.0))).on_hover_text(i18n::tr("`.model` や `.subckt` に付けた名前。上の本文と同じ名前にします"));
                    ui.label(i18n::tr("ノード順のピン番号"));
                    ui.add(egui::TextEdit::singleline(&mut self.sim_pins).desired_width(160.0).min_size(egui::vec2(160.0, 0.0)).hint_text(i18n::tr("例: A K"))).on_hover_text(i18n::tr("モデルの端子の順番に、部品のピン番号を並べます。例: ダイオードなら A K (アノード カソード)、トランジスタなら C B E の順"));
                });
                ui.small(i18n::tr("モデルの端子とピンの対応は、「③ ピン」の表の「モデルの端子」の列で選びます。"));
                self.unit_model_ui(ui);
                crate::icons::help_label(ui, "このモデルの限界", "このモデルの限界 (1行に1つ。実物との違いを書くと、部品を選んだときに表示されます)");
                ui.add(
                    egui::TextEdit::multiline(&mut self.sim_limits)
                        .desired_rows(3)
                        .desired_width(f32::INFINITY)
                        .hint_text(i18n::tr("例: 温度による変化は扱いません。
    接合容量は扱いません。")),
                );
            }

    }

    /// The tab of the pins.
    pub(super) fn tab_pins(&mut self, ui: &mut egui::Ui) {
            if self.sheet.has_doc() {
                if crate::widgets::primary_button_wide(ui, None, "PDFのピン表を囲んで取り込む・比べる").on_hover_text(i18n::tr("データシートの窓で、ピン表をドラッグで囲みます。番号と名前を読み取り、確認してからこのピン表に入れます (置き換え・あとに足す)。「比べるだけ」を選ぶと、ピン表は変えずに、食い違いを探します")).clicked() {
                    self.pick_msg = None;
                    self.sheet.start_pin_select();
                }
                ui.small(i18n::tr("データシートの「ピン配置」の表を囲みます"));
            }
            self.pin_table_ui(ui);
            ui.add_space(6.0);
            self.symbol_layout_ui(ui);
            ui.add_space(6.0);
            egui::CollapsingHeader::new(i18n::tr("まとめて貼り付ける (文字で編集)")).id_salt("pins_text").default_open(false).show(ui, |ui| {
                ui.small(i18n::tr("1行に「番号 名前 [向き] [gap=空き] [sim]」。向きは left / right / top / bottom で、省略すると前半が左、後半が右です。gap=1 は、記号でそのピンの前にピン1本分の空きを入れます。sim はシミュレーション専用のピン (基板にパッドを出さない) です。データシートや回路図からの貼り付けに使います"));
                ui.add(egui::TextEdit::multiline(&mut self.pins_text).desired_rows(6).desired_width(f32::INFINITY).font(egui::TextStyle::Monospace)).on_hover_text(i18n::tr("ピンの定義を1行に1つ書きます。例: `1 IN+ left` (番号 名前 向き)。NC は未接続のピンです。上の表と同じものです"));
            });
            self.pin_check_ui(ui);
    }

    /// The tab of the board shape, in three parts: the pads (land pattern, thermal pad, extra pads and holes), the body (height and
    /// outline) and the 3D shape.
    pub(super) fn tab_package(&mut self, ui: &mut egui::Ui) {
        self.pads_section(ui);
        ui.add_space(6.0);
        self.body_section(ui);
        ui.add_space(6.0);
        self.step3d_ui(ui);
        self.solidcraft_ui(ui);
    }

    /// 1. パッド: the package kind, the built-in footprint or the dimensions, the thermal pad, the extra pads and holes.
    fn pads_section(&mut self, ui: &mut egui::Ui) {
        ui.group(|ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(i18n::tr("パッド (ランドパターン)")).strong());
                if self.pad_edit.is_none()
                    && ui
                        .button(i18n::tr("絵で直す…"))
                        .on_hover_text(i18n::tr("いまのパッドを絵の上で 1 つずつ直します。クリックで選び、ドラッグで動かし、形 (角丸・四角・長円・円)・大きさ・穴を数字で直し、パッドを足す・消すことができます。データシートの推奨ランドが、寸法の欄で作れない並びのときに"))
                        .clicked()
                {
                    self.start_pad_edit();
                }
            });
            if let Some(err) = self.pad_edit_error.take() {
                ui.colored_label(crate::theme::error(), i18n::trf!("絵で直すのを始められません: {}", i18n::tr_dyn(&err)));
            }
            if self.pad_edit.is_some() {
                self.pad_edit_ui(ui);
                return;
            }
            if self.keep_package {
                ui.horizontal_wrapped(|ui| {
                    ui.colored_label(crate::theme::warn(), i18n::tr("この部品のパッドは、1つずつ指定されています (下の寸法は使われていません)。"));
                    if ui.button(i18n::tr("寸法で作り直す")).on_hover_text(i18n::tr("いまのパッドを捨てて、下の寸法 (ピッチ・列間隔など) からパッドを作り直します。ピンの数と並びが合うか、右の絵で確かめてください。標準のフットプリントを選んでも置き換えられます")).clicked() {
                        self.keep_package = false;
                    }
                });
            }
            ui.horizontal(|ui| {
                crate::icons::help_label(ui, "パッケージ", "パッドの並びの作り方です。「寸法で指定」は、データシートの推奨ランドパターンの寸法 (mm) から作ります (パッド数はピン数に合わせます)。「標準の形」は、0603 のチップや DIP・ピンヘッダなど、あらかじめ用意された形をそのまま使います (ピン番号は形ごとのピン名に合わせます)");
                let shown = if !self.fp_preset.is_empty() {
                    self.fp_preset.clone()
                } else {
                    format!("{}: {}", i18n::tr("寸法で指定"), i18n::tr(pkg_label(self.pkg)))
                };
                egui::ComboBox::from_id_salt("pkg_pick").selected_text(shown).width(260.0).show_ui(ui, |ui| {
                    ui.small(i18n::tr("寸法で指定 (下の寸法の欄から作ります)"));
                    for (k, tip) in [
                        (PkgKind::Chip2, "抵抗・コンデンサ・ダイオードなど、足が2つのチップ部品"),
                        (PkgKind::Dual, "足が左右の2列に並ぶ IC (SOIC、DIP など)"),
                        (PkgKind::Quad, "足が四方に並ぶ IC (QFP、QFN など)"),
                        (PkgKind::Row, "足が1列に並ぶ部品 (ピンヘッダ、コネクタなど)。ランドパターンが無いリード付き部品は、外形寸法から決める欄も出ます"),
                        (PkgKind::Row2, "足が2列に並ぶヘッダ・ボックスヘッダ (2×N)。番号は 1 2 / 3 4 / … と列をまたぎます (IC の DIP は反時計回りなので「デュアル」で作ります)"),
                    ] {
                        if ui.selectable_label(self.fp_preset.is_empty() && self.pkg == k, i18n::tr(pkg_label(k))).on_hover_text(i18n::tr(tip)).clicked() {
                            self.set_pkg(k);
                            self.fp_preset.clear();
                        }
                    }
                    ui.separator();
                    ui.small(i18n::tr("標準の形 (選ぶと、下の寸法の代わりにこの形を使います)"));
                    for n in pcb_core::footprints::names() {
                        ui.selectable_value(&mut self.fp_preset, n.clone(), n);
                    }
                }).response.on_hover_text(i18n::tr("寸法から作るか、用意された標準の形を使うかを選びます"));
            });
            self.chip_land_ui(ui);
            let preset = !self.fp_preset.is_empty();
            if preset {
                ui.small(i18n::tr("標準の形を使っているので、下の寸法は使われません (「寸法で指定」を選ぶと、また効きます)"));
            }
            crate::widgets::unless_ui(ui, preset.then_some("標準の形を使っているので、寸法は使いません (「寸法で指定」を選ぶと効きます)"), |ui| {
                self.pad_dimensions(ui);
                let targets = self.package_targets();
                self.pick_row(ui, &targets);
                self.dim_check_ui(ui);
                if self.pkg == PkgKind::Row {
                    self.thru_ui(ui);
                }
            });
            if matches!(self.pkg, PkgKind::Dual | PkgKind::Quad) {
                ui.checkbox(&mut self.thermal_on, i18n::tr("放熱パッド (ICの裏の大きなパッド) を付ける")).on_hover_text(i18n::tr("QFN・ESOP・SOT-223 などの、裏や中央にある大きなパッド。ここで大きさとピン番号を入れると、パッケージの中心に置きます。ピン表にもそのピンの行を足してください (例: 9 GND)。発注前チェックで、サーマルビアが足りないと注意します"));
                if self.thermal_on {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(i18n::tr("ピン番号"));
                        ui.add(egui::TextEdit::singleline(&mut self.thermal_pin).desired_width(40.0).min_size(egui::vec2(40.0, 0.0)).hint_text("9")).on_hover_text(i18n::tr("放熱パッドのピン番号。ピン表にある番号にします (GND につなぐことが多い)"));
                        ui.add(egui::DragValue::new(&mut self.thermal_w).speed(0.01).range(0.1..=50.0).prefix(i18n::tr("幅 ")).suffix(" mm")).on_hover_text(i18n::tr("データシートの推奨ランドパターンの、放熱パッドの幅"));
                        ui.add(egui::DragValue::new(&mut self.thermal_h).speed(0.01).range(0.1..=50.0).prefix(i18n::tr("長さ ")).suffix(" mm")).on_hover_text(i18n::tr("データシートの推奨ランドパターンの、放熱パッドの長さ"));
                    });
                }
            }
            egui::CollapsingHeader::new(i18n::tr("追加のパッドと穴 (USBの固定脚・位置決めの穴・長穴)")).id_salt("part_extras").default_open(!self.extras.trim().is_empty()).show(ui, |ui| {
                crate::icons::help_small(ui, "固定用の脚・穴について", "USB・DCジャック・ピンソケットなどは、信号のピンのほかに、基板に固定するための脚や穴があります。ここに足すと、部品を置いたとき一緒に付き、部品を動かしたり回したりするとついてきます。製造ファイルのドリルにも出ます");
                self.extras_table_ui(ui);
                egui::CollapsingHeader::new(i18n::tr("文字で編集 (貼り付け・コメント)")).id_salt("extras_text").default_open(false).show(ui, |ui| {
                    ui.small(i18n::tr(EXTRAS_HELP));
                    ui.horizontal_wrapped(|ui| {
                        ui.label(i18n::tr("例を足す:"));
                        for (label, line, tip) in EXTRAS_EXAMPLES {
                            let tip = format!("{}\n{}", i18n::tr(tip), i18n::tr("数字は例です。データシートの推奨ランドパターンの寸法に直してください"));
                            if ui.small_button(i18n::tr(label)).on_hover_text(tip).clicked() {
                                if !self.extras.is_empty() && !self.extras.ends_with('\n') {
                                    self.extras.push('\n');
                                }
                                // the table has each example line with its English first word (leg / hole / pad), which the parser also takes
                                self.extras.push_str(i18n::tr(line));
                            }
                        }
                    });
                    ui.add(egui::TextEdit::multiline(&mut self.extras).desired_rows(4).desired_width(f32::INFINITY).font(egui::TextStyle::Monospace).hint_text(i18n::tr("脚 SH -6.5 0 2.0 3.0 1.2")))
                        .on_hover_text(i18n::tr("追加のパッドと穴を1行に1つ書きます。# で始まる行は無視します。上の表と同じものです"));
                });
            });
            ui.checkbox(&mut self.land_unverified, i18n::tr("ランドパターンは概算 (データシートの図面と照らし合わせていない)"))
                .on_hover_text(i18n::tr("パッドの位置と大きさを、データシートの推奨ランドパターンから読み取ったのではなく、見当で入れたときに付けます。付けた部品を置いた基板は、発注の準備のチェックで「ランドパターンが概算の部品があります」と注意されます。図面と照合したら外してください"));
        });
    }

    /// The dimensions of the chosen package kind, two to a row: a label and its box.
    fn pad_dimensions(&mut self, ui: &mut egui::Ui) {
        let mut rows: Vec<(&str, &mut f64)> = vec![("ピッチ", &mut self.pitch)];
        match self.pkg {
            PkgKind::Chip2 => rows.extend([("パッド長", &mut self.len), ("パッド幅", &mut self.width)]),
            PkgKind::Dual => {
                rows.extend([("列間隔", &mut self.row), ("パッド長", &mut self.len), ("パッド幅", &mut self.width)]);
                if self.tht {
                    rows.push(("穴径", &mut self.drill));
                }
            }
            PkgKind::Quad => rows.extend([("対向パッド間隔", &mut self.span), ("パッド長", &mut self.len), ("パッド幅", &mut self.width)]),
            PkgKind::Row => rows.extend([("パッド径", &mut self.pad_d), ("穴径", &mut self.drill)]),
            PkgKind::Row2 => rows.extend([("列間隔", &mut self.row), ("パッド径", &mut self.pad_d), ("穴径", &mut self.drill)]),
        }
        egui::Grid::new("pad_dims").num_columns(4).spacing([8.0, 4.0]).show(ui, |ui| {
            let n = rows.len();
            for (i, (label, v)) in rows.into_iter().enumerate() {
                ui.label(i18n::tr(label));
                ui.add(egui::DragValue::new(v).speed(0.01).range(0.0..=100.0).suffix(" mm")).on_hover_text(i18n::tr(pkg_tip(label)));
                if i % 2 == 1 || i + 1 == n {
                    ui.end_row();
                }
            }
        });
        if self.pkg == PkgKind::Dual {
            ui.checkbox(&mut self.tht, i18n::tr("スルーホール(DIP)")).on_hover_text(i18n::tr("足を基板の穴に通す形 (DIP) にします。オフなら面実装 (表面にはんだ付け)"));
        }
    }

    /// 2. 本体: the height from the side view and the outline of the top view, with the orientation mark.
    fn body_section(&mut self, ui: &mut egui::Ui) {
        ui.group(|ui| {
            ui.set_width(ui.available_width());
            ui.label(egui::RichText::new(i18n::tr("本体 (シルクの外形と高さ)")).strong()).on_hover_text(i18n::tr("外形は、基板のシルク (白い線) になります。高さはシルクには出ず、3D表示とケースに入るかの確認に使います"));
            ui.horizontal_wrapped(|ui| {
                // 0 means "not given": say so instead of a height of 0.00 mm, which read like a value
                let unset = self.height == 0.0;
                let dv = egui::DragValue::new(&mut self.height).speed(0.01).range(0.0..=100.0).prefix(i18n::tr("高さ "));
                let dv = if unset { dv.custom_formatter(|_, _| i18n::tr("未入力").to_string()) } else { dv.suffix(" mm") };
                ui.add(dv).on_hover_text(i18n::tr("データシートの側面図の、基板からの本体の高さ。0 のままなら、3D表示は名前から推測します。ケースに入るかの確認と、3D表示の本体の高さに使います"));
                ui.small(i18n::tr("データシートの側面図から"));
            });
            ui.checkbox(&mut self.body_on, i18n::tr("シルクに本体の外形 (上面図の幅×長さ) を描く")).on_hover_text(i18n::tr("データシートの外形寸法 (3面図の上面図) の、部品の本体の大きさを入れます。基板のシルク (白い線) に本体の輪郭が出て、向きの印 (1番ピンの点・カソードの棒・＋) も付きます。パッドに重なる所は自動で避けます。3D表示でも、この幅×長さ×上の高さの本体になります"));
            if self.body_on {
                let bar = crate::widgets::segment_bar(ui, &[("四角", None), ("円", None)], Some(usize::from(self.body_circle)));
                bar[0].clone().on_hover_text(i18n::tr("四角い本体 (IC、チップ部品)"));
                bar[1].clone().on_hover_text(i18n::tr("丸い本体 (ラジアルの電解コンデンサ、LED)"));
                if bar[0].clicked() {
                    self.body_circle = false;
                }
                if bar[1].clicked() {
                    self.body_circle = true;
                }
                ui.horizontal_wrapped(|ui| {
                    let dv = |ui: &mut egui::Ui, label: &str, v: &mut f64, lo: f64| {
                        ui.add(egui::DragValue::new(v).speed(0.01).range(lo..=100.0).prefix(format!("{} ", i18n::tr(label))).suffix(" mm")).on_hover_text(i18n::tr(body_tip(label)));
                    };
                    dv(ui, if self.body_circle { "直径" } else { "幅" }, &mut self.body_w, 0.1);
                    if !self.body_circle {
                        dv(ui, "長さ", &mut self.body_h, 0.1);
                    }
                    dv(ui, "中心X", &mut self.body_x, -100.0);
                    dv(ui, "中心Y", &mut self.body_y, -100.0);
                });
                ui.label(i18n::tr("向きの印"));
                let marks = [
                    (BodyMark::None, "なし", "印を付けません"),
                    (BodyMark::Dot, "点", "本体の角の内側に点を打ちます。ICの1番ピンの印です"),
                    (BodyMark::Bar, "棒", "本体の端の近くに線を引きます。ダイオードのカソードや、LEDの平らな側の印です"),
                    (BodyMark::Plus, "＋", "極性のあるコンデンサの ＋ 側の印です"),
                ];
                let items: Vec<(&str, Option<&str>)> = marks.iter().map(|m| (m.1, None)).collect();
                let bar = crate::widgets::segment_bar(ui, &items, marks.iter().position(|m| m.0 == self.body_mark));
                for (n, (m, _, tip)) in marks.iter().enumerate() {
                    bar[n].clone().on_hover_text(i18n::tr(tip));
                    if bar[n].clicked() {
                        self.body_mark = *m;
                    }
                }
                ui.horizontal_wrapped(|ui| {
                    if self.body_mark != BodyMark::None {
                        ui.label(i18n::tr("のピン"));
                        ui.add(egui::TextEdit::singleline(&mut self.body_pin).desired_width(40.0).min_size(egui::vec2(40.0, 0.0)).hint_text("1")).on_hover_text(i18n::tr("印を付けるピンの番号。空なら最初のパッド (1番ピン)。ダイオードのカソードなら K、電解コンデンサの＋なら＋側のピン番号"));
                    }
                });
            }
        });
    }
}


/// Hover text of a package dimension box of the part form (data sheet "recommended land pattern").
pub(super) fn pkg_tip(label: &str) -> &'static str {
    match label {
        "ピッチ" => "隣り合う足の中心どうしの間隔 (mm)。例: 1.27、0.65、2.54",
        "パッド長" => "はんだ付けする銅の四角 (パッド) の長さ。データシートの推奨ランドパターンの値",
        "パッド幅" => "パッドの幅。足の幅より少し広くします",
        "列間隔" => "向かい合う足の列の中心どうしの間隔 (mm)。DIP の 0.3 インチ幅なら 7.62、2列のピンヘッダなら 2.54",
        "対向パッド間隔" => "向かい合うパッドの外側から外側まで (または中心から中心まで) の距離。データシートの推奨寸法を見ます",
        "パッド径" => "パッド (丸い銅) の直径",
        "穴径" => "スルーホールの穴の直径。足の太さ + 0.2〜0.3mm",
        _ => "データシートの推奨ランドパターンの寸法 (mm)",
    }
}

/// Hover text of a body dimension box (data sheet "package outline").
pub(super) fn body_tip(label: &str) -> &'static str {
    match label {
        "幅" => "本体の横の大きさ (データシートの外形寸法の E など)。パッドの列と直角の向きではなく、基板の X 方向です",
        "直径" => "丸い本体の直径 (データシートの D)",
        "長さ" => "本体の縦の大きさ (基板の Y 方向)",
        "中心X" => "本体の中心の、部品の原点 (パッケージの中心) からのずれ (X)。ふつうは 0",
        _ => "本体の中心の、部品の原点 (パッケージの中心) からのずれ (Y)。ふつうは 0 (1列に並ぶ部品は、1番ピンが原点なので、列の真ん中)",
    }
}

impl PartForm {
    /// Part numbers and a kind of part the data sheet suggests: buttons that fill the name and the category.
    /// They are guesses from the title, so they are only offered.
    fn sheet_candidates(&mut self, ui: &mut egui::Ui) {
        let Some(c) = self.sheet.candidates() else { return };
        let (names, category) = (c.names.clone(), c.category);
        if names.is_empty() && category.is_none() {
            return;
        }
        ui.horizontal_wrapped(|ui| {
            if !names.is_empty() {
                ui.small(i18n::tr("部品名の候補"));
                for n in &names {
                    if ui.small_button(n).on_hover_text(i18n::tr("データシートの題名やファイル名から見つけた型番です。押すと部品名に入ります。違うときは「PDFから選ぶ」で、PDFの上でクリックして入れます")).clicked() {
                        self.name = n.clone();
                    }
                }
            }
            if let Some(cat) = category {
                ui.small(i18n::tr("分類の候補"));
                if ui.small_button(cat).on_hover_text(i18n::tr("データシートの題名と本文の言葉からの推測です。押すとカテゴリに入ります")).clicked() {
                    self.category = cat.to_string();
                }
            }
        });
    }
}

/// The name of a package kind in the drop-down.
fn pkg_label(k: PkgKind) -> &'static str {
    match k {
        PkgKind::Chip2 => "2端子チップ",
        PkgKind::Dual => "デュアル (SOIC/DIP)",
        PkgKind::Quad => "クアッド (QFP)",
        PkgKind::Row => "1列 (ヘッダ)",
        PkgKind::Row2 => "2列 (ヘッダ 2×N)",
    }
}

impl PartForm {
    /// "過渡熱抵抗 (Zth)": points of the data sheet's transient thermal impedance curve, fitted to Foster stages (`sim_core::fit_foster`)
    /// that the temperature-over-time run uses for the short pulses.
    fn zth_ui(&mut self, ui: &mut egui::Ui) {
        egui::CollapsingHeader::new(i18n::tr("過渡熱抵抗 (Zth、短いパルスの温度)")).id_salt("rt_zth").default_open(!self.rt_zth.trim().is_empty()).show(ui, |ui| {
            ui.label(egui::RichText::new(i18n::tr("パワー MOSFET やトランジスタのデータシートにある「Transient Thermal Impedance」の曲線 (横軸がパルスの時間、縦軸が Zth) から点を読み、段 (熱抵抗と時定数の組) に当てはめます。「温度の時間変化」で、短いパルスの温度の山が合うようになります")).weak());
            ui.horizontal(|ui| {
                ui.label(i18n::tr("曲線の点: 時間 [s] Zth [K/W]")).on_hover_text(i18n::tr("1 行に 1 点。単一パルス (Single Pulse) の曲線を、左の立ち上がりから右の平らになる所まで 6〜10 点。デューティ比の付いた曲線ではなく単一パルスのものを読みます。縦軸が「正規化」(r(t)) のときは、θjc を掛けて K/W にします"));
                if self.sheet.has_doc() && ui.small_button(i18n::tr("グラフから読む")).on_hover_text(i18n::tr("データシートの窓が、図の見出し (Transient Thermal Impedance など) から Zth のグラフのページへ移ります。目盛りと曲線の上をクリックして点を読みます (両軸とも対数)")).clicked() {
                    self.sheet.start_graph(Some(super::graph_reader::Dest::Zth));
                }
            });
            ui.add(egui::TextEdit::multiline(&mut self.rt_zth_points).desired_rows(3).desired_width(220.0).font(egui::TextStyle::Monospace).hint_text("100u 0.05\n1m 0.2\n10m 0.6\n100m 1.2\n1 1.6"));
            if ui.button(i18n::tr("段に当てはめる")).on_hover_text(i18n::tr("点に合う段 (最大 4 段) を探して、下の「段」に入れます。合い方 (ずれの大きさ) も出します")).clicked() {
                self.rt_zth_msg = Some(super::parse::zth_points(&self.rt_zth_points).and_then(|pts| sim_core::fit_foster(&pts, 4)).map(|(st, err)| {
                    self.rt_zth = st.iter().map(|[r, t]| format!("{} {}", super::graph_reader::short(*r), super::graph_reader::short(*t))).collect::<Vec<_>>().join("\n");
                    let total: f64 = st.iter().map(|s| s[0]).sum();
                    format!("{} 段に当てはめました (点とのずれ 平均 {:.1} %、熱抵抗の合計 {:.3} K/W = 長いパルスの Zth)", st.len(), err * 100.0, total)
                }));
            }
            match &self.rt_zth_msg {
                Some(Ok(m)) => {
                    ui.colored_label(crate::theme::ok(), m);
                }
                Some(Err(e)) => {
                    ui.colored_label(crate::theme::error(), e);
                }
                None => {}
            }
            ui.label(i18n::tr("段: 熱抵抗 [K/W] 時定数 [s]")).on_hover_text(i18n::tr("1 行に 1 段。温度の上がり方は、電力 × Σ 熱抵抗 × (1 − e^(−時間 ÷ 時定数))。熱抵抗の合計は接合部からケースまで (θjc) で、部品の熱抵抗 θ の残り (ケースから空気まで) は、熱容量の 1 段として足されます"));
            ui.add(egui::TextEdit::multiline(&mut self.rt_zth).desired_rows(2).desired_width(220.0).font(egui::TextStyle::Monospace).hint_text("0.2 1m\n0.6 20m\n1.2 500m"));
        });
    }
}

