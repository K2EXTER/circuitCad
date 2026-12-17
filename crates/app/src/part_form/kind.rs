use super::*;

/// A starting point for a new part: the symbol, the pins, the package, the body and the letter of the part number of
/// one kind of part. Nothing more than starting values: each of them can be changed afterwards, and the template that
/// makes the model (`tabs.rs` `TEMPLATES`) is chosen apart from it.
pub(super) struct Preset {
    pub id: &'static str,
    pub label: &'static str,
    pub tip: &'static str,
    pub kind: PartType,
}

pub(super) const PRESETS: &[Preset] = &[
    Preset { id: "ic", label: "IC", kind: PartType::Ic, tip: "オペアンプ・レギュレータ・マイコンなど。足が2列に並ぶ (SOIC・DIP) 形を例に、ピン・パッケージ・本体の外形が入ります。QFN や放熱パッドは「④ 部品の形」で選びます" },
    Preset { id: "comparator", label: "コンパレータ", kind: PartType::Ic, tip: "2 つの電圧を比べて High / Low を出す IC。記号は三角形に段の印、ピンは 2 回路入りの 8 ピン (LM393 と同じ並び: 1 回路めを記号に、2 回路めはユニット B)" },
    Preset { id: "npn", label: "NPN トランジスタ", kind: PartType::Transistor, tip: "ベース電流でコレクタ→エミッタの電流を制御する。負荷を GND 側で切り替える。足が1列の形 (TO-92 など) を例に入ります" },
    Preset { id: "pnp", label: "PNP トランジスタ", kind: PartType::Transistor, tip: "NPN と電流の向きが逆。電源側で切り替える" },
    Preset { id: "nmos", label: "Nch MOSFET", kind: PartType::Transistor, tip: "ゲート電圧で制御。大電流のスイッチに向く" },
    Preset { id: "pmos", label: "Pch MOSFET", kind: PartType::Transistor, tip: "N チャネルと極性が逆。電源側で切り替える" },
    Preset { id: "diode", label: "整流・スイッチングダイオード", kind: PartType::Diode, tip: "電流を一方向に流す。足が2本の形 (DO-35 など) を例に入り、カソードの棒も付きます" },
    Preset { id: "schottky", label: "ショットキーダイオード", kind: PartType::Diode, tip: "順方向の電圧降下が小さい。棒の両端が S 形の記号" },
    Preset { id: "zener", label: "ツェナーダイオード", kind: PartType::Diode, tip: "逆向きで電圧を一定に保つ。棒の両端が Z 形の記号" },
    Preset { id: "led", label: "LED", kind: PartType::Diode, tip: "光るダイオード。記号に光の矢印が付きます" },
    Preset { id: "tvs", label: "TVS ダイオード", kind: PartType::Diode, tip: "サージ・静電気を吸収する保護用のダイオード" },
    Preset { id: "photodiode", label: "フォトダイオード", kind: PartType::Diode, tip: "光を受けて電流を流すダイオード" },
    Preset { id: "ceramic", label: "積層セラミックコンデンサ", kind: PartType::Capacitor, tip: "チップ部品。小さくて高い周波数に強い。極性なし。電圧がかかると容量が減ります" },
    Preset { id: "electrolytic", label: "電解コンデンサ", kind: PartType::Capacitor, tip: "リード付きの円筒形。容量が大きく、電源の平滑に使う。極性があり、ESR は大きめ" },
    Preset { id: "tantalum", label: "タンタルコンデンサ", kind: PartType::Capacitor, tip: "小さくて容量が大きい。極性があり、耐圧に余裕を見ないと壊れます" },
    Preset { id: "film", label: "フィルムコンデンサ", kind: PartType::Capacitor, tip: "リード付きの箱形。極性なし。ESR・ESL が小さく、容量が安定します" },
    Preset { id: "r_chip", label: "チップ抵抗", kind: PartType::Resistor, tip: "面実装の小さい抵抗 (0603・0805 など)" },
    Preset { id: "r_lead", label: "リード付き抵抗", kind: PartType::Resistor, tip: "足を基板の穴に通す抵抗" },
    Preset { id: "l_chip", label: "チップコイル", kind: PartType::Inductor, tip: "面実装のチップインダクタ" },
    Preset { id: "l_lead", label: "リード付きコイル", kind: PartType::Inductor, tip: "足を基板の穴に通すコイル" },
    Preset { id: "crystal", label: "水晶・発振子", kind: PartType::Ic, tip: "水晶・セラミック発振子。記号の形が水晶になり、ピンは X1・GND・X2・GND の 4 つ (2 端子のものは「③ ピン」で 2 つに)" },
    Preset { id: "conn1", label: "コネクタ 1列 (ピンヘッダ)", kind: PartType::Connector, tip: "ピンが1列に並ぶヘッダ・端子台。番号は端から 1, 2, 3 …" },
    Preset { id: "conn2", label: "コネクタ 2列 (2×N ヘッダ)", kind: PartType::Connector, tip: "ピンが2列に並ぶヘッダ・ボックスヘッダ (書き込み用の 2×3・2×5、Raspberry Pi の 2×20 など)。番号は 1 2 / 3 4 / … と、2つの列をまたいで振ります" },
];

/// One row of "作る部品": what a new part starts from. A row is a preset (the symbol, pins, package and body) and the
/// template that makes the model from data sheet figures (`tabs.rs` `TEMPLATES`), either of which may be missing
/// (`template` "" = none). The two tables stay apart because they do not pair one to one: the MOSFET template serves
/// Nch and Pch, an opened part uses a template without a preset.
pub(super) struct Row {
    pub id: &'static str,
    pub label: &'static str,
    pub group: &'static str,
    pub preset: &'static str,
    pub template: &'static str,
}

const fn row(id: &'static str, label: &'static str, group: &'static str, preset: &'static str, template: &'static str) -> Row {
    Row { id, label, group, preset, template }
}

pub(super) const ROWS: &[Row] = &[
    row("opamp", "オペアンプ", "IC", "ic", "opamp_box"),
    row("reg", "3 端子レギュレータ", "IC", "ic", "reg_box"),
    row("vref", "電圧基準", "IC", "ic", "vref_box"),
    row("setldo", "SET ピンの LDO", "IC", "ic", "setldo_box"),
    row("buck", "降圧 DC-DC", "IC", "ic", "buck_box"),
    row("charger", "充電 IC", "IC", "ic", "tpl_charger"),
    row("comparator", "コンパレータ", "IC", "comparator", "cmp_box"),
    row("logic", "ロジック IC", "IC", "ic", "tpl_logic"),
    row("ic", "そのほかの IC", "IC", "ic", ""),
    row("nmos", "Nch MOSFET", "トランジスタ", "nmos", "mosfet"),
    row("pmos", "Pch MOSFET", "トランジスタ", "pmos", "mosfet"),
    row("npn", "NPN トランジスタ", "トランジスタ", "npn", "bjt"),
    row("pnp", "PNP トランジスタ", "トランジスタ", "pnp", "bjt"),
    row("darlington", "ダーリントン", "トランジスタ", "npn", "darl_box"),
    row("diode", "整流・スイッチングダイオード", "ダイオード", "diode", "diode"),
    row("schottky", "ショットキーダイオード", "ダイオード", "schottky", "diode"),
    row("zener", "ツェナーダイオード", "ダイオード", "zener", "zener_box"),
    row("led", "LED", "ダイオード", "led", "diode"),
    row("tvs", "TVS ダイオード", "ダイオード", "tvs", "tvs_box"),
    row("photodiode", "フォトダイオード", "ダイオード", "photodiode", "photodiode"),
    row("ceramic", "積層セラミックコンデンサ", "コンデンサ", "ceramic", "passive"),
    row("electrolytic", "電解コンデンサ", "コンデンサ", "electrolytic", "passive"),
    row("tantalum", "タンタルコンデンサ", "コンデンサ", "tantalum", "passive"),
    row("film", "フィルムコンデンサ", "コンデンサ", "film", "passive"),
    row("r_chip", "チップ抵抗", "抵抗・コイル", "r_chip", "passive"),
    row("r_lead", "リード付き抵抗", "抵抗・コイル", "r_lead", "passive"),
    row("ntc", "NTC サーミスタ", "抵抗・コイル", "r_chip", "ntc_box"),
    row("l_chip", "チップコイル", "抵抗・コイル", "l_chip", "passive"),
    row("l_lead", "リード付きコイル", "抵抗・コイル", "l_lead", "passive"),
    row("bead", "フェライトビーズ", "抵抗・コイル", "l_chip", "emi_box"),
    row("cmchoke", "コモンモードチョーク", "抵抗・コイル", "l_chip", "emi_box"),
    row("crystal", "水晶・発振子", "そのほか", "crystal", "xtal_box"),
    row("relay", "リレー", "そのほか", "ic", "relay_box"),
    row("opto", "フォトカプラ", "そのほか", "ic", "opto_box"),
    row("conn1", "コネクタ 1列 (ピンヘッダ)", "そのほか", "conn1", ""),
    row("conn2", "コネクタ 2列 (2×N ヘッダ)", "そのほか", "conn2", ""),
];

impl PartForm {
    /// The row of "作る部品" the form stands on: the one chosen, else (a form started from a script) the first row
    /// of its preset and template.
    pub(super) fn row_now(&self) -> Option<&'static Row> {
        if let Some(r) = self.row_id.and_then(|id| ROWS.iter().find(|r| r.id == id)) {
            return Some(r);
        }
        let preset = self.preset_now()?;
        ROWS.iter().find(|r| r.preset == preset && r.id == preset).or_else(|| ROWS.iter().find(|r| r.preset == preset))
    }

    /// The preset the form's kind of part answers to (None = none chosen, or a part that is none of them).
    pub(super) fn preset_now(&self) -> Option<&'static str> {
        let leaded = self.ptype_sub == "leaded";
        Some(match self.ptype? {
            PartType::Ic => match self.glyph.as_str() {
                "crystal" => "crystal",
                "comparator" => "comparator",
                _ => "ic",
            },
            PartType::Transistor => ["npn", "pnp", "nmos", "pmos"].into_iter().find(|g| *g == self.glyph)?,
            PartType::Diode => ["schottky", "zener", "led", "tvs", "tvs_bi", "photodiode"].into_iter().find(|g| *g == self.glyph).unwrap_or("diode"),
            PartType::Capacitor => ["ceramic", "electrolytic", "tantalum", "film"].into_iter().find(|g| *g == self.ptype_sub)?,
            PartType::Resistor => if leaded { "r_lead" } else { "r_chip" },
            PartType::Inductor => if leaded { "l_lead" } else { "l_chip" },
            PartType::Connector => if self.pkg == PkgKind::Row2 { "conn2" } else { "conn1" },
        })
    }

    /// The starting values of a preset, over whatever the form holds.
    pub(super) fn apply_preset(&mut self, id: &'static str) {
        let Some(p) = PRESETS.iter().find(|p| p.id == id) else { return };
        if !matches!(p.kind, PartType::Capacitor | PartType::Resistor | PartType::Inductor) {
            self.apply_type(p.kind);
        }
        self.apply_variant(p);
        self.type_base = Some(self.fingerprint());
    }

    /// The part of a preset that differs inside one kind (NPN / Nch, the kind of capacitor, one row / two): what a
    /// change between two presets of the same kind does, keeping what was typed.
    fn apply_variant(&mut self, p: &Preset) {
        match p.kind {
            PartType::Ic if p.id == "crystal" => {
                self.glyph = "crystal".into();
                self.prefix = "Y".into();
                self.pins_text = "1 X1\n2 GND\n3 X2\n4 GND".into();
            }
            PartType::Ic if p.id == "comparator" => {
                self.glyph = "comparator".into();
                self.pins_text = "3 IN+ left\n2 IN- left\n1 OUT right\n8 VCC top\n4 GND bottom\n5 IN+ left unit=B\n6 IN- left unit=B\n7 OUT right unit=B".into();
                self.fit_body();
            }
            PartType::Ic => {}
            PartType::Transistor => self.set_transistor(p.id),
            PartType::Diode => self.glyph = p.id.into(),
            PartType::Capacitor => self.set_capacitor(p.id),
            PartType::Resistor | PartType::Inductor => self.set_resistor_or_inductor(p.kind, if p.id.ends_with("lead") { "leaded" } else { "chip" }),
            PartType::Connector => self.set_connector_rows(if p.id == "conn2" { PkgKind::Row2 } else { PkgKind::Row }),
        }
    }

    /// The first choice of a new part, in one row: what to make. A row of the list fills the symbol, pins, package and
    /// body with a starting point and opens the template that makes the model, when it has one (the preset and the
    /// template were two choices side by side, each of which then asked for the other).
    pub(super) fn kind_bar(&mut self, ui: &mut egui::Ui) {
        // an opened part keeps what it has: the rows only give a new part its starting values
        if self.editing().is_some() {
            return;
        }
        if self.type_base.is_none() {
            self.type_base = Some(if self.ptype.is_some() { self.fingerprint() } else { PartForm::default().fingerprint() });
        }
        let now = self.row_now().map(|r| r.id);
        let mut chosen = None;
        ui.horizontal(|ui| {
            crate::icons::help_label(ui, "作る部品", "作る部品を選ぶと、記号・ピン・パッケージ・本体・部品番号の頭文字に、その部品の例が入ります。データシートの値からモデルを作る「かんたん作成」のある部品は、その入力欄も下に出ます。入れたあとは、どれも自由に変えられます (記号は下の「記号の形」、ピンは「③ ピン」、形は「④ 部品の形」)。一覧に無い部品は、いちばん近いものを選ぶか、選ばずにそのまま入れます");
            let shown = now.and_then(|id| ROWS.iter().find(|r| r.id == id)).map_or(i18n::tr("選ぶ…").to_string(), |r| i18n::tr(r.label).to_string());
            egui::ComboBox::from_id_salt("part_row").selected_text(shown).width(280.0).height(560.0).show_ui(ui, |ui| {
                ui.add(egui::TextEdit::singleline(&mut self.row_search).hint_text(i18n::tr("探す (例: MOSFET、コンデンサ)")).desired_width(f32::INFINITY))
                    .on_hover_text(i18n::tr("名前の一部を入れると、一覧を絞ります"));
                let find = self.row_search.trim().to_lowercase();
                let mut group = "";
                for r in ROWS {
                    let label = i18n::tr(r.label);
                    if !find.is_empty() && !label.to_lowercase().contains(&find) && !i18n::tr(r.group).to_lowercase().contains(&find) {
                        continue;
                    }
                    if r.group != group {
                        group = r.group;
                        ui.label(egui::RichText::new(i18n::tr(group)).small().weak());
                    }
                    let tip = PRESETS.iter().find(|p| p.id == r.preset).map_or("", |p| p.tip);
                    let made = super::tabs::template_tip(r.template);
                    let resp = ui.selectable_label(now == Some(r.id), label).on_hover_text(i18n::tr(tip));
                    let resp = if made.is_empty() { resp } else { resp.on_hover_text(i18n::trf!("かんたん作成: {}", i18n::tr(made))) };
                    if resp.clicked() {
                        chosen = Some(r);
                    }
                }
            });
        });
        if let Some(r) = chosen {
            self.row_search.clear();
            let Some(p) = PRESETS.iter().find(|p| p.id == r.preset) else { return };
            // nothing typed since the last choice: the new one is still only a starting point, so it needs no question
            let untouched = self.type_base.as_deref() == Some(self.fingerprint().as_str());
            if self.preset_now() == Some(p.id) {
                // the same symbol, pins and package: only the template changes
                self.stand_on(r);
            } else if self.ptype == Some(p.kind) && !matches!(p.kind, PartType::Ic) {
                self.apply_variant(p);
                if untouched {
                    self.type_base = Some(self.fingerprint());
                }
                self.stand_on(r);
            } else if untouched {
                self.apply_preset(p.id);
                self.stand_on(r);
            } else {
                self.pending_type = Some(r.id);
            }
        }
        if let Some(r) = self.pending_type.and_then(|id| ROWS.iter().find(|r| r.id == id)) {
            let name = r.label;
            ui.horizontal_wrapped(|ui| {
                ui.colored_label(crate::theme::warn(), i18n::trf!("「{name}」にすると、入力したピン表・パッケージ・本体などが、その初期値に置き換わります。"));
                if ui.button(i18n::tr("置き換える")).on_hover_text(i18n::tr("入力した内容を捨てて、選んだ部品の初期値にします")).clicked() {
                    self.apply_preset(r.preset);
                    self.stand_on(r);
                    self.pending_type = None;
                }
                if ui.button(i18n::tr("やめる")).on_hover_text(i18n::tr("いまの入力をそのまま残します")).clicked() {
                    self.pending_type = None;
                }
            });
        }
    }

    /// The form now stands on this row: its name shows at the top and its template (or none) below.
    fn stand_on(&mut self, r: &'static Row) {
        self.row_id = Some(r.id);
        self.quick = Some(r.template);
    }

    /// A new form on the row of this id, as a click on it gives (for tests and scripts).
    pub fn start_row(&mut self, id: &str) {
        if let Some(r) = ROWS.iter().find(|r| r.id == id) {
            self.apply_preset(r.preset);
            self.stand_on(r);
        }
    }

    /// The fields a kind of part fills in, as one text: two equal texts mean nothing was typed in between.
    pub(super) fn fingerprint(&self) -> String {
        format!(
            "{:?}",
            (
                (&self.name, &self.category, &self.prefix, &self.value, &self.description, &self.pins_text, &self.glyph, &self.extras),
                (self.pkg as u8, self.pitch, self.row, self.span, self.len, self.width, self.pad_d, self.drill, self.tht),
                (self.thermal_on, &self.thermal_pin, self.thermal_w, self.thermal_h),
                (self.body_on, self.body_circle, self.body_w, self.body_h, self.body_x, self.body_y, self.height, &self.body_pin),
            )
        )
    }

    /// Shows one tab ("basic", "ratings", "sim", "pins", "package"), for scripts and screenshots.
    pub fn show_tab(&mut self, name: &str) {
        self.tab = match name {
            "basic" => FormTab::Basic,
            "ratings" => FormTab::Basic,
            "sim" => FormTab::Sim,
            "pins" => FormTab::Pins,
            "package" => FormTab::Package,
            _ => return,
        };
    }

    /// The checklist of what to look up that the kind of part chosen at the top settles (None = still open: an IC
    /// may be an op-amp or a regulator, or no kind was chosen).
    pub(super) fn checklist_for_type(&self) -> Option<usize> {
        let by_name = |head: &str| CHECKLISTS.iter().position(|c| c.0.starts_with(head));
        // the symbol the part is drawn with (an opened part with the automatic symbol is a MOSFET by its name and pins)
        let glyph = self.glyph_now();
        match self.ptype? {
            // a new IC says what it is by its row of "作る部品"
            PartType::Ic => match self.row_id? {
                "opamp" => by_name("オペアンプ"),
                "reg" | "vref" | "setldo" | "buck" => by_name("レギュレータ"),
                "ic" => None,
                _ => by_name("そのほか"),
            },
            PartType::Transistor => by_name(if matches!(glyph.as_str(), "nmos" | "pmos") { "MOSFET" } else { "トランジスタ" }),
            PartType::Diode => by_name(if glyph == "zener" { "ツェナー" } else { "ダイオード" }),
            PartType::Capacitor if self.pas_polar => by_name("電解コンデンサ"),
            PartType::Connector => by_name("コネクタ"),
            PartType::Capacitor | PartType::Resistor | PartType::Inductor => by_name("そのほか"),
        }
    }

    /// A form that starts from this kind of part ("ic", "transistor", "nmos", "pmos", "npn", "pnp", "diode", "chip", "connector", "connector2"), for scripts and screenshots.
    pub fn for_type(name: &str) -> Self {
        let mut f = PartForm::default();
        // a kind of capacitor by its own name ("chip" is the small ceramic one)
        let name = if name == "chip" { "ceramic" } else { name };
        // a row of "作る部品" by its id ("opamp", "ntc", "relay" …): what a click on it gives
        if ROWS.iter().any(|r| r.id == name) {
            f.start_row(name);
            return f;
        }
        if let Some(k) = ["ceramic", "electrolytic", "tantalum", "film"].into_iter().find(|k| *k == name) {
            f.set_capacitor(k);
            return f;
        }
        // "nmos" / "pmos": a transistor of that kind (its MOSFET section shows)
        if matches!(name, "nmos" | "pmos" | "npn" | "pnp") {
            f.apply_type(PartType::Transistor);
            f.set_transistor(name);
            return f;
        }
        // "connector2": a connector as a 2-row header (2x5)
        if name == "connector2" {
            f.apply_type(PartType::Connector);
            f.set_connector_rows(PkgKind::Row2);
            f.follow_body();
            return f;
        }
        if let Some((t, _, _)) = PART_TYPES.iter().find(|(t, _, _)| format!("{t:?}").eq_ignore_ascii_case(name)) {
            f.apply_type(*t);
        }
        f
    }

    pub(super) fn apply_type(&mut self, t: PartType) {
        self.ptype = Some(t);
        self.fp_preset.clear();
        self.thermal_on = false;
        self.extras.clear();
        self.body_pin.clear();
        self.body_fit = None;
        match t {
            PartType::Ic => {
                // the ratings list starts at a regulator (the first kind of IC), not at the diode
                self.rt_kind = CHECKLISTS.iter().position(|c| c.0.starts_with("レギュレータ")).unwrap_or(0);
                self.prefix = "U".into();
                self.glyph.clear();
                self.pins_text = "1 IN\n2 GND\n3 OUT\n4 VCC".into();
                self.pkg = PkgKind::Dual;
                self.tht = false;
                (self.pitch, self.row, self.len, self.width) = (1.27, 5.4, 1.55, 0.6);
                self.body_on = true;
                self.body_circle = false;
                self.body_mark = BodyMark::Dot;
                self.fit_body();
            }
            PartType::Transistor => {
                self.prefix = "Q".into();
                self.pkg = PkgKind::Row;
                (self.pitch, self.pad_d, self.drill) = (2.54, 1.5, 0.8);
                self.body_on = false;
                self.set_transistor("npn");
            }
            PartType::Diode => {
                self.prefix = "D".into();
                self.glyph = "diode".into();
                self.pins_text = "1 K right\n2 A left".into();
                self.pkg = PkgKind::Row;
                (self.pitch, self.pad_d, self.drill) = (7.62, 1.8, 0.9);
                self.body_on = true;
                self.body_circle = false;
                self.row_body(3.8, 1.8);
                self.body_mark = BodyMark::Bar;
                self.body_pin = "1".into();
            }
            PartType::Capacitor => {
                self.set_capacitor("ceramic");
            }
            PartType::Resistor | PartType::Inductor => {
                self.set_resistor_or_inductor(t, "chip");
            }
            PartType::Connector => {
                self.prefix = "J".into();
                self.glyph.clear();
                // one side, in order, like the header itself (the automatic sides split 1 2 | 3 4 across the box)
                self.pins_text = CONNECTOR_PINS.into();
                self.pkg = PkgKind::Row;
                (self.pitch, self.pad_d, self.drill) = (2.54, 1.7, 1.0);
                self.body_on = true;
                self.body_circle = false;
                self.span_body(2.5);
                self.body_mark = BodyMark::Dot;
            }
        }
    }

    /// Starting points for the kinds of capacitor: the footprint, the polarity, the height and the name prefix.
    pub(super) fn set_capacitor(&mut self, kind: &'static str) {
        self.ptype = Some(PartType::Capacitor);
        self.ptype_sub = kind;
        self.pas_kind = PassiveKind::Capacitor;
        self.body_fit = None;
        self.prefix = "C".into();
        self.pas_polar = matches!(kind, "electrolytic" | "tantalum");
        self.glyph = if self.pas_polar { "electrolytic" } else { "capacitor" }.into();
        self.pins_text = if self.pas_polar { "1 + left\n2 - right" } else { "1 1 left\n2 2 right" }.into();
        self.body_on = false;
        self.thermal_on = false;
        self.extras.clear();
        match kind {
            "ceramic" => {
                self.fp_preset.clear();
                self.pkg = PkgKind::Chip2;
                (self.pitch, self.len, self.width) = (1.65, 0.8, 0.95);
                self.height = 0.0;
            }
            "electrolytic" => {
                self.fp_preset = "CP_Radial_D5_P2.0".into();
                self.height = 11.0;
            }
            "tantalum" => {
                self.fp_preset = "CP_Radial_D5_P2.0".into();
                self.height = 7.0;
            }
            _ => {
                self.fp_preset = "C_Disc_5.08".into();
                self.height = 9.0;
            }
        }
        let head = match kind {
            "electrolytic" => "CE_",
            "tantalum" => "CT_",
            "film" => "CF_",
            _ => "C_",
        };
        if self.name.trim().is_empty() {
            self.name = head.into();
        } else if let Some(rest) = ["CE_", "CT_", "CF_", "C_"].iter().find_map(|h| self.name.strip_prefix(h)) {
            self.name = format!("{head}{rest}");
        }
    }

    pub(super) fn set_resistor_or_inductor(&mut self, t: PartType, shape: &'static str) {
        let resistor = t == PartType::Resistor;
        self.ptype = Some(t);
        self.ptype_sub = shape;
        self.pas_kind = if resistor { PassiveKind::Resistor } else { PassiveKind::Inductor };
        self.body_fit = None;
        self.prefix = if resistor { "R" } else { "L" }.into();
        self.glyph = if resistor { "resistor" } else { "inductor" }.into();
        self.pins_text = "1 1 left\n2 2 right".into();
        self.pas_polar = false;
        self.body_on = false;
        self.thermal_on = false;
        self.extras.clear();
        if shape == "chip" {
            self.fp_preset.clear();
            self.pkg = PkgKind::Chip2;
            (self.pitch, self.len, self.width) = if resistor { (1.65, 0.8, 0.95) } else { (1.825, 1.025, 1.4) };
            self.height = 0.0;
        } else {
            self.fp_preset = "R_Axial_10.16".into();
            self.height = if resistor { 2.4 } else { 5.0 };
        }
    }

    pub(super) fn set_transistor(&mut self, kind: &str) {
        self.glyph = kind.into();
        // pin numbers 1 2 3 along the row; the sides decide where each lead leaves the symbol
        self.pins_text = match kind {
            "npn" => "1 E bottom\n2 B left\n3 C top",
            "pnp" => "1 E top\n2 B left\n3 C bottom",
            "nmos" => "1 S bottom\n2 G left\n3 D top",
            _ => "1 S top\n2 G left\n3 D bottom",
        }
        .into();
    }

    /// A connector in one row or two. The starting pins follow (4 in a row, a 2x5 header) while they are untouched.
    pub(super) fn set_connector_rows(&mut self, k: PkgKind) {
        let two = header_2xn_pins(5);
        if k == PkgKind::Row2 && self.pins_text == CONNECTOR_PINS {
            self.pins_text = two;
        } else if k == PkgKind::Row && self.pins_text == two {
            self.pins_text = CONNECTOR_PINS.into();
        }
        self.set_pkg(k);
    }

    /// Changes the kind of package. Into a 2-row header the rows are a pitch apart (as on a header) and the pins
    /// of a one-sided table go to the symbol's two sides 1 2 / 3 4 / ... like the header; out of it they go back to one side.
    pub(super) fn set_pkg(&mut self, k: PkgKind) {
        if k == PkgKind::Row2 && self.pkg != PkgKind::Row2 {
            self.row = self.pitch;
            self.pin_sides_across(true);
        } else if k != PkgKind::Row2 && self.pkg == PkgKind::Row2 {
            self.pin_sides_across(false);
        }
        self.pkg = k;
    }

    /// Sides of the pins: `across` = odd pins left and even pins right (from all on one side or all automatic);
    /// otherwise all left (from that alternation). Sides chosen any other way are left alone.
    fn pin_sides_across(&mut self, across: bool) {
        let mut rows = pintable::rows_of(&self.pins_text);
        let Some(first) = rows.first().map(|r| r.side.clone()) else { return };
        let one_side = rows.iter().all(|r| r.side == first) && (first.is_empty() || first == "left");
        let alternating = rows.len() >= 2 && rows.iter().enumerate().all(|(i, r)| r.side == if i % 2 == 0 { "left" } else { "right" });
        if across && one_side {
            for (i, r) in rows.iter_mut().enumerate() {
                r.side = if i % 2 == 0 { "left" } else { "right" }.into();
            }
        } else if !across && alternating {
            for r in rows.iter_mut() {
                r.side = "left".into();
            }
        } else {
            return;
        }
        self.pins_text = pintable::text_of(&rows);
    }

    /// How many pads the pin table gives.
    fn pad_count(&self) -> usize {
        self.pins_text.lines().filter(|l| !l.trim().is_empty()).count()
    }

    /// The body (w, h, x, y) a fit gives for the pads as they are now; None when the package is not the one the fit is for.
    /// A single row runs from pad 1 at the origin down -y (`PackageSpec::SingleRow`), so its body is long in y and
    /// centred on the middle of the row, not on pad 1.
    pub(super) fn body_for(&self, fit: BodyFit) -> Option<[f64; 4]> {
        let n = self.pad_count().max(1);
        let middle = -((n - 1) as f64) * self.pitch / 2.0;
        match fit {
            BodyFit::Dual if self.pkg == PkgKind::Dual => {
                let rows = (n.max(2) / 2).saturating_sub(1);
                Some([(self.row - 1.5).max(1.0), self.pitch * rows as f64 + 1.1, 0.0, 0.0])
            }
            BodyFit::Span(across) if self.pkg == PkgKind::Row => Some([across, n as f64 * self.pitch, 0.0, middle]),
            // a 2-row header: both rows, odd pins at x = 0 and even pins at x = row spacing
            BodyFit::Span(across) if self.pkg == PkgKind::Row2 => {
                let rows = n.div_ceil(2).max(1);
                Some([self.row + across, rows as f64 * self.pitch, self.row / 2.0, -((rows - 1) as f64) * self.pitch / 2.0])
            }
            BodyFit::Middle(along, across) if self.pkg == PkgKind::Row => Some([across, along, 0.0, middle]),
            _ => None,
        }
    }

    fn set_body_fit(&mut self, fit: BodyFit) {
        if let Some(v) = self.body_for(fit) {
            [self.body_w, self.body_h, self.body_x, self.body_y] = v;
            self.body_fit = Some((fit, v));
        }
    }

    /// A body that fits the pads of a dual-row IC (the data sheet's outline is the value to type; this is a start).
    pub(super) fn fit_body(&mut self) {
        self.set_body_fit(BodyFit::Dual);
    }

    /// A body of a fixed size (`along` the row x `across` it) in the middle of a single row: a diode between its holes.
    pub(super) fn row_body(&mut self, along: f64, across: f64) {
        self.set_body_fit(BodyFit::Middle(along, across));
    }

    /// A body over the whole single row, `across` wide: a pin header.
    pub(super) fn span_body(&mut self, across: f64) {
        self.set_body_fit(BodyFit::Span(across));
    }

    /// Keeps a fitted body on the pads when the pins or the pitch change (a 4-pin IC made 8-pin had its pads outside
    /// the outline). A body whose numbers were typed, or that was made round, is left as it is.
    pub(super) fn follow_body(&mut self) {
        let Some((fit, last)) = self.body_fit else { return };
        if self.body_circle || [self.body_w, self.body_h, self.body_x, self.body_y] != last {
            self.body_fit = None;
            return;
        }
        if let Some(v) = self.body_for(fit).filter(|v| *v != last) {
            [self.body_w, self.body_h, self.body_x, self.body_y] = v;
            self.body_fit = Some((fit, v));
        }
    }
}

/// The starting pins of a connector: one side, in order, like the header itself (the automatic sides split 1 2 | 3 4
/// across the box).
pub(super) const CONNECTOR_PINS: &str = "1 1 left\n2 2 left\n3 3 left\n4 4 left";

/// The pins of a 2xN header: odd pins on the left, even on the right, as the header is numbered.
pub(super) fn header_2xn_pins(n: usize) -> String {
    (1..=2 * n).map(|i| format!("{i} {i} {}", if i % 2 == 1 { "left" } else { "right" })).collect::<Vec<_>>().join("\n")
}
