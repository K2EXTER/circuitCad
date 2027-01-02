//! The part lists of the left panel: basic parts, the library tree and the part-making buttons.

use super::*;

/// Which family of the tree a library part belongs to under the basic part `k` (None = not under this one).
fn part_family(k: Kind, d: &PartDef) -> Option<&'static str> {
    match k {
        Kind::Capacitor => d.capacitor_family(),
        _ => match (k, d.symbol().glyph.as_str()) {
            (Kind::Diode, "diode") => Some("整流・スイッチング"),
            (Kind::Diode, "schottky") => Some("ショットキー"),
            (Kind::Diode, "zener") => Some("ツェナー"),
            (Kind::Npn, "npn") => Some("NPN"),
            (Kind::Npn, "pnp") => Some("PNP"),
            (Kind::Npn, "nmos") => Some("MOSFET Nch"),
            (Kind::Npn, "pmos") => Some("MOSFET Pch"),
            _ => None,
        },
    }
}

/// One line about each family, shown under its name in the tree.
fn family_tip(family: &str) -> &'static str {
    match family {
        "整流・スイッチング" => "電流を一方向に流します。1N400x は電源の整流、1N4148 は小信号の高速スイッチ用です",
        "ショットキー" => "順方向の電圧降下が小さく (約0.3〜0.5V) 高速。電源の整流や逆流防止に向きます。逆方向の漏れ電流は大きめです",
        "ツェナー" => "逆向きにつなぐと、決まった電圧 (ツェナー電圧) で電流が流れ、電圧を一定に保ちます。基準電圧や簡単な保護に使います",
        "NPN" => "ベース電流で、コレクタからエミッタへ流れる電流を制御します。負荷を GND 側で切り替える (ローサイド) のに使います",
        "PNP" => "NPN と電流の向きが逆。電源側で負荷を切り替える (ハイサイド) のに使います",
        "MOSFET Nch" => "ゲート電圧で制御します。ゲートに電流がほとんど要らず、大電流のスイッチに向きます (GND 側で切り替える)",
        "MOSFET Pch" => "N チャネルと極性が逆。電源側で負荷を切り替える (ハイサイド) のに使います",
        _ => cap_tip(family),
    }
}

fn cap_tip(family: &str) -> &'static str {
    match family {
        "電解" => "容量が大きく、電源の平滑に使います。極性があり、逆につなぐと壊れます。ESR が大きめです",
        "高分子" => "電解の中身を導電性高分子にしたもの。ESR がふつうの電解の数分の 1 で、寒くても増えず、リップル電流をたくさん流せます。DC-DC の入力と出力に向きます。極性があり、漏れ電流は電解より多めです",
        "タンタル" => "小さくて容量が大きく、ESR は電解より小さめ。極性があり、耐圧に余裕を見ないと壊れます",
        "フィルム" => "極性なし。ESR・ESL が小さく、温度や電圧で容量が変わりにくいので、フィルタやタイミングに向きます",
        _ => "極性なし。小さくて高い周波数に強い、チップ部品の定番です。電圧がかかると容量が減ります",
    }
}

impl SchEditor {
    /// The part lists and the part-making buttons (below the tools and the selected part's settings).
    pub(crate) fn panel_parts(&mut self, ui: &mut egui::Ui) {
        crate::widgets::group_gap(ui);
        ui.spacing_mut().item_spacing.y = 5.0;
        let mut chosen = None;
        // what the lists need from the whole library (thousands of series values), worked out once per library
        let index = self.lib_index();
        // library parts hang under the basic part of their kind (capacitor, diode, transistor), grouped by family
        let families = &index.families;
        let basic_title = if self.basic_open { egui::RichText::new(i18n::tr("基本の部品")).strong() } else { egui::RichText::new(i18n::tr("基本の部品")) };
        let (_, basic_clicked) = crate::widgets::band_header(ui, "basic", basic_title, self.basic_open, true, |ui| {
            crate::widgets::well(ui, |ui| {
            ui.small(i18n::tr("クリックして配置 / Rキーで回転"));
            // two columns of cells (symbol and name); a kind with library parts (capacitor, diode, transistor) opens a menu of its kinds
            let gap = 4.0;
            let width = ((ui.available_width() - gap) / 2.0).floor();
            for row in Kind::PALETTE.chunks(2) {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = gap;
                    for k in row {
                        // lit for the plain part, and for a library part of its kinds (picked from its menu)
                        let selected = self.tool == Tool::Place
                            && match self.place_lib.and_then(|i| self.library.get(i)) {
                                None => self.place == *k,
                                Some(d) => families.iter().any(|(fk, _)| fk == k) && part_family(*k, d).is_some(),
                            };
                        let family = families.iter().find(|(fk, _)| fk == k);
                        let title = match k {
                            Kind::Npn if family.is_some() => "トランジスタ".to_string(),
                            _ => k.label(),
                        };
                        let resp = palette_cell(ui, width, *k, &i18n::tr_dyn(&title), selected, family.is_some());
                        let mut click = false;
                        if let Some((_, kinds)) = family {
                            let resp = resp.on_hover_text(i18n::tr("押すと、基本の部品と、ライブラリの種類 (型番つき) を選ぶメニューが出ます"));
                            egui::Popup::menu(&resp).show(|ui| {
                                if ui.button(i18n::trf!("{} (基本)", k.label())).on_hover_text(i18n::tr_dyn(kind_tip(*k))).clicked() {
                                    click = true;
                                }
                                ui.separator();
                                // the families as headings in one list, not submenus (at most two levels: choose the cell, then the part)
                                egui::ScrollArea::vertical().max_height(360.0).show(ui, |ui| {
                                    for (fam, parts) in kinds.iter() {
                                        crate::widgets::heading_inline(ui, fam.to_string()).on_hover_text(i18n::tr_dyn(family_tip(fam)));
                                        for &i in parts {
                                            let sel = self.tool == Tool::Place && self.place_lib == Some(i);
                                            if ui.selectable_label(sel, &self.library[i].name).on_hover_ui(|ui| lib_hover_ui(ui, &self.library[i])).clicked() {
                                                chosen = Some(i);
                                                ui.close();
                                            }
                                        }
                                        ui.add_space(crate::theme::SPACE_S);
                                    }
                                });
                            });
                        } else {
                            click = resp.on_hover_text(i18n::tr_dyn(kind_tip(*k))).clicked();
                        }
                        if click {
                            self.tool = Tool::Place;
                            self.place_lib = None;
                            self.place = *k;
                            self.pending = None;
                        }
                    }
                });
            }
            });
        });
        // the two lists take turns: opening one closes the other, so the open list has the height of the panel
        if basic_clicked {
            self.basic_open = !self.basic_open;
            if self.basic_open {
                self.lib.open = false;
            }
        }
        // a series (one part per value) counts as one part and shows as one row: the chosen value's part, else its default value's
        // and a line of series in several sizes (Panasonic ERJ) as one row too: the chosen size's, else the line's default size
        let chosen_series = self.place_lib.and_then(|k| self.library.get(k)).and_then(|d| part_lib::series::member(&d.name)).map(|(x, _)| x);
        let chosen_family = self.place_lib.and_then(|k| self.library.get(k)).and_then(|d| part_lib::capfamily::member(&d.name)).map(|(x, _)| x.series.clone());
        let chosen_drum = self.place_lib.and_then(|k| self.library.get(k)).and_then(|d| part_lib::drumfam::member(&d.name)).map(|(x, _)| x.series.clone());
        let reps: Vec<usize> = part_lib::series::all()
            .zip(&index.series_defaults)
            .filter_map(|(s, &default)| {
                let line_chosen = chosen_series.is_some_and(|c| !s.line.is_empty() && c.line == s.line && c.maker == s.maker);
                if chosen_series.is_some_and(|c| c.series == s.series) {
                    self.place_lib
                } else if line_chosen || part_lib::series::line_default(s).series != s.series {
                    None
                } else {
                    default
                }
            })
            .chain(
                part_lib::capfamily::bundled()
                    .iter()
                    .zip(&index.family_defaults)
                    .filter_map(|(f, &default)| if chosen_family.as_deref() == Some(f.series.as_str()) { self.place_lib } else { default }),
            )
            .chain(
                part_lib::drumfam::families()
                    .iter()
                    .zip(&index.drum_defaults)
                    .filter_map(|(f, &default)| if chosen_drum.as_deref() == Some(f.series.as_str()) { self.place_lib } else { default }),
            )
            .collect();
        let library_count = index.plain_count + reps.len();
        let library_title = crate::widgets::count_title(ui, "ライブラリ部品", library_count);
        // the list fills what the panel shows below it, less what came under the list last frame (the part card, tall for a series
        // with its drums, and the buttons), so the panel itself does not have to scroll: its bar would sit next to the list's
        let below_id = egui::Id::new("lib_list_below");
        let below = ui.data(|d| d.get_temp::<f32>(below_id)).unwrap_or(215.0);
        let mut list_end: Option<f32> = None;
        let mut open_choose = false;
        let (_, library_clicked) = crate::widgets::band_header(ui, "library", library_title, self.lib.open, true, |ui| {
            // everything inside the library group sits in one sunken well joined to the band; the indent line is not needed there
            crate::widgets::well(ui, |ui| {
            ui.visuals_mut().indent_has_left_vline = false;
            ui.add(egui::TextEdit::singleline(&mut self.lib.filter).hint_text(i18n::tr("検索 (名前・説明・ピン名・パッケージ)")).desired_width(f32::INFINITY).margin(egui::Margin::symmetric(6, 7)))
                .on_hover_text(i18n::tr("部品名のほか、説明、ピンの名前、パッケージ名 (例: SOT-23、TO-92) でも探せます"));
            let cat_of = |i: usize| index.cat[i].as_str();
            let cats = &index.cats;
            ui.horizontal(|ui| {
                // the same width and height as the search field above: it takes what the "◎のみ" box leaves
                ui.spacing_mut().button_padding.y = 5.0;
                let combo_width = ui.available_width() - 76.0;
                egui::ComboBox::from_id_salt("lib_cat")
                    .width(combo_width)
                    .selected_text(if self.lib.cat.is_empty() { i18n::tr("すべてのカテゴリ").to_string() } else { i18n::tr_dyn(&self.lib.cat) })
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut self.lib.cat, String::new(), i18n::tr("すべてのカテゴリ"));
                        for c in cats {
                            ui.selectable_value(&mut self.lib.cat, c.clone(), i18n::tr_dyn(c));
                        }
                    }).response.on_hover_text(i18n::tr("ライブラリ部品の分類。選んだ分類だけを一覧に出します"));
                ui.checkbox(&mut self.lib.sim_only, i18n::tr("◎のみ")).on_hover_text(i18n::tr("◎ は、シミュレーションモデルのある部品の印です。入れると、◎ の部品だけを表示します (◎ のない部品は、基板づくり用です)"));
            });
            if ui.add_sized([ui.available_width(), 26.0], egui::Button::new(i18n::tr("条件から選ぶ…"))).on_hover_text(i18n::tr("型番を知らなくても、かかる電圧・流す電流・欲しい値から、合う部品を探せます (コイル・コンデンサ・ヒューズ・MOSFET・ダイオード・レギュレータなど)")).clicked() {
                open_choose = true;
            }
            let f = self.lib.filter.to_lowercase();
            let filtering = !f.is_empty() || !self.lib.cat.is_empty() || self.lib.sim_only;
            // which parts pass the search / category / simulation filters
            // each hit with how well it matched: the name first, then the series, category, pins and footprint, and the description last
            // (a search for "555" listed three electrolytics whose descriptions give a ripple current of 555 mA among the timer)
            let mut ranked: Vec<(u8, usize)> = (0..self.library.len())
                .filter_map(|i| {
                    let d = &self.library[i];
                    if (!self.lib.cat.is_empty() && self.lib.cat != cat_of(i)) || (self.lib.sim_only && d.sim.is_none()) {
                        return None;
                    }
                    // a series' other values only when the search is that part number
                    if index.in_series[i] && !reps.contains(&i) {
                        return (!f.is_empty() && d.name.to_lowercase() == f).then_some((0, i));
                    }
                    if f.is_empty() {
                        return Some((0, i));
                    }
                    let pins = d.pins.iter().map(|p| p.name.as_str()).collect::<Vec<_>>().join(" ");
                    let series = part_lib::series::member(&d.name)
                        .map(|(s, _)| format!("{} {} {}", s.series, s.maker, s.quality.join(" ")))
                        .or_else(|| part_lib::capfamily::member(&d.name).map(|(f, _)| format!("{} {} {} {}", f.series, f.maker, f.kind, f.feature)))
                        .or_else(|| part_lib::drumfam::member(&d.name).map(|(f, _)| format!("{} {} {} {} {}", f.series, f.maker, f.kind, f.size, f.search)))
                        .unwrap_or_default();
                    // on the English screen the English words find a part too
                    let (cat_en, text_en) = if i18n::is_ja() { Default::default() } else { (i18n::tr_dyn(cat_of(i)), i18n::tr_text(&d.description)) };
                    match_rank(&f, &d.name, &[cat_of(i), pins.as_str(), d.footprint_name().as_str(), series.as_str(), cat_en.as_str()], &format!("{}\n{text_en}", d.description)).map(|r| (r, i))
                })
                .collect();
            ranked.sort_by_key(|(rank, _)| *rank);
            let rank_of: std::collections::HashMap<usize, u8> = ranked.iter().map(|&(r, i)| (i, r)).collect();
            let shown: Vec<usize> = ranked.into_iter().map(|(_, i)| i).collect();
            // the list fills what is left of the window (the part card and "部品を作る" stay below it)
            let list_height = (ui.clip_rect().bottom() - ui.cursor().top() - below - 8.0).clamp(120.0, 900.0);
            let by_name = |n: &String| self.library.iter().position(|d| &d.name == n);
            let favs: Vec<usize> = self.lib.prefs.fav.iter().filter_map(by_name).collect();
            let recents: Vec<usize> = self.lib.prefs.recent.iter().filter_map(by_name).filter(|i| !favs.contains(i)).collect();
            let mut toggle_fav: Option<String> = None;
            let mut edit_part: Option<PartDef> = None;
            let mut base_part: Option<PartDef> = None;
            let mut export_part: Option<PartDef> = None;
            let mut delete_part: Option<String> = None;
            let mut row = |ui: &mut egui::Ui, i: usize, selected: bool, prefs: &library::LibPrefs| {
                let d = &self.library[i];
                ui.horizontal(|ui| {
                    let fav = prefs.is_fav(&d.name);
                    if ui.add(egui::Button::new(egui::RichText::new(if fav { "★" } else { "☆" }).color(if fav { Color32::from_rgb(240, 190, 40) } else { Color32::GRAY })).frame(false).small())
                        .on_hover_text(if fav { i18n::tr("お気に入りから外します") } else { i18n::tr("お気に入りに入れます。一覧の先頭に出ます") })
                        .clicked()
                    {
                        toggle_fav = Some(d.name.clone());
                    }
                    let mark = if d.sim.is_some() { " ◎" } else { "" };
                    let (rect, pic) = ui.allocate_exact_size(egui::vec2(34.0, 24.0), egui::Sense::click());
                    let color = if selected { ui.visuals().selection.stroke.color } else { ui.visuals().text_color() };
                    super::symbols::paint_lines_preview(ui.painter(), rect, &super::symbol_lines(&d.symbol()), color);
                    // a series' row: its name and the value now chosen; the value is changed on the card below
                    // the value stays readable: a row too long for the panel leaves the size (or kind) out
                    let fits = |long: String, short: String| {
                        let font = egui::TextStyle::Button.resolve(ui.style());
                        let room = ui.available_width() - 2.0 * ui.spacing().button_padding.x;
                        if ui.painter().layout_no_wrap(long.clone(), font, Color32::WHITE).size().x <= room { long } else { short }
                    };
                    let (label, hover) = match (part_lib::series::member(&d.name), part_lib::capfamily::member(&d.name)) {
                        (Some((s, v)), _) => (format!("{} {} … {}{mark}", s.series, s.size, part_lib::series::ohms_text(v)).replace("  ", " "), series_hover(s)),
                        (None, Some((f, m))) => {
                            let value = format!("{} {}{mark}", part_lib::capfamily::volt_text(m.volts), part_lib::capfamily::cap_text(m.cap_uf));
                            (fits(format!("{} {} … {value}", f.series, f.kind), format!("{} … {value}", f.series)), family_hover(f))
                        }
                        (None, None) => match part_lib::drumfam::member(&d.name) {
                            Some((f, m)) => (fits(format!("{} {} … {}{mark}", f.series, f.size, m.label), format!("{} … {}{mark}", f.series, m.label)), drum_hover(f)),
                            None => (format!("{}{mark}", d.name), lib_hover(d)),
                        },
                    };
                    // translated only when it is shown: the list has a hover for every row
                    if (pic | ui.selectable_label(selected, label)).on_hover_ui(|ui| _ = ui.label(i18n::tr_text(&hover))).clicked() {
                        chosen = Some(i);
                    }
                    if let Some((s, _)) = part_lib::series::member(&d.name) {
                        for q in &s.quality {
                            ui.small(egui::RichText::new(q).color(crate::theme::info())).on_hover_text(i18n::tr_dyn(quality_tip(q)));
                        }
                    }
                });
            };
            egui::ScrollArea::vertical().max_height(list_height).auto_shrink([false, true]).show(ui, |ui| {
                // a long row (a capacitor family's "CGA X8R・X8L 積層セラミック … 16V 10µF") ends in "…" at the edge: a row does not
                // wrap, and the list would otherwise grow wider than the panel (the hover has the whole name)
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
                let sel = |i: usize| self.tool == Tool::Place && self.place_lib == Some(i);
                if !filtering {
                    for (title, ids, tip) in [("★ お気に入り", &favs, "☆ を押した部品"), ("最近使った部品", &recents, "最近置いた部品 (新しい順)")] {
                        if !ids.is_empty() {
                            ui.label(egui::RichText::new(i18n::tr(title)).small().strong()).on_hover_text(i18n::tr(tip));
                            for &i in ids {
                                row(ui, i, sel(i), &self.lib.prefs);
                            }
                            ui.add_space(4.0);
                        }
                    }
                }
                // grouped by category (folded unless searching), then by name
                // within a category the better matches first; the categories holding a name match before the others
                let rank = |i: usize| rank_of.get(&i).copied().unwrap_or(0);
                let mut order = shown.clone();
                order.sort_by_key(|&i| (cat_of(i), rank(i), self.library[i].name.to_lowercase()));
                let mut groups: Vec<(String, Vec<usize>)> = vec![];
                for i in order {
                    let c = cat_of(i).to_string();
                    match groups.last_mut() {
                        Some((g, v)) if *g == c => v.push(i),
                        _ => groups.push((c, vec![i])),
                    }
                }
                groups.sort_by_key(|(_, ids)| ids.iter().map(|&i| rank(i)).min().unwrap_or(0));
                if groups.is_empty() {
                    ui.small(i18n::tr("条件に合う部品がありません。検索の文字やカテゴリを変えてみてください"));
                }
                for (c, ids) in groups {
                    let holds_selected = ids.iter().any(|&i| sel(i));
                    let mut h = egui::CollapsingHeader::new(crate::widgets::count_title(ui, &c, ids.len())).id_salt(("libcat", &c));
                    if filtering || holds_selected {
                        h = h.open(Some(true));
                    }
                    h.show(ui, |ui| {
                        for &i in &ids {
                            row(ui, i, sel(i), &self.lib.prefs);
                        }
                    });
                }
            });
            list_end = Some(ui.cursor().top());
            // a line under the scrolling part: a row cut by the edge reads as scrolled, not as overlapping the notes below
            ui.add_space(2.0);
            ui.separator();
            if let Some(n) = toggle_fav {
                self.lib.prefs.toggle_fav(&n);
                self.lib.prefs.save(&self.lib.dir);
            }
            // the part number to switch to: another value of a series, another voltage, capacitance or case of a capacitor family
            let mut switch_to: Option<String> = None;
            let (mut open_series, mut delete_series): (Option<String>, Option<String>) = (None, None);
            if let Some(d) = self.place_lib.and_then(|k| self.library.get(k)) {
                let member = part_lib::series::member(&d.name);
                let family = part_lib::capfamily::member(&d.name);
                ui.group(|ui| {
                    // the name and whether it simulates, in one row at the top
                    ui.horizontal(|ui| {
                        ui.strong(&d.name);
                        if d.sim.is_some() {
                            ui.small(egui::RichText::new(i18n::tr("◎ モデルあり")).color(crate::theme::info()))
                                .on_hover_text(i18n::tr("シミュレーションモデルがあります。回路図に置いて解析できます"));
                        } else {
                            ui.small(i18n::tr("モデルなし")).on_hover_text(i18n::tr("シミュレーションモデルがありません (基板設計用)。解析では使えません"));
                        }
                    });
                    if let Some((s, v)) = member {
                        switch_to = series_value_ui(ui, s, v, &mut self.series_value);
                    }
                    if let Some((f, m)) = family {
                        switch_to = cap_family_ui(ui, f, m, &d.description);
                    }
                    if let Some((f, m)) = part_lib::drumfam::member(&d.name) {
                        switch_to = drum_family_ui(ui, f, m);
                    }
                    ui.small(i18n::trf!("パッケージ: {}", d.footprint_name()));
                    // the first sentence of the description; the rest, where the model comes from and the pins fold under "詳しく", so a long
                    // description (a maker's series runs to ten lines) does not push the list and the buttons out of the panel. A capacitor
                    // family's card already says the series on its top line and the value on its drums: the sentence would repeat them
                    let first = if family.is_some() { "" } else { i18n::first_sentence(&d.description) };
                    if !first.is_empty() {
                        ui.add(egui::Label::new(egui::RichText::new(i18n::tr_text(first)).small()).wrap()).on_hover_ui(|ui| _ = ui.label(i18n::tr_text(&d.description)));
                    }
                    egui::CollapsingHeader::new(i18n::tr("詳しく")).id_salt("lib_details").default_open(false).show(ui, |ui| {
                        if first.len() < d.description.trim().len() {
                            ui.small(i18n::tr_text(&d.description));
                        }
                        if let Some(m) = &d.sim {
                            super::origin_ui(ui, &d.name, m, "lib_origin");
                            limits_ui(ui, &m.limits, "lib_limits");
                        }
                        // a heading, not a fold inside "詳しく" (at most two levels); a long pin list scrolls
                        crate::widgets::section_heading(ui, i18n::trf!("ピン表 ({})", d.pins.len()));
                        egui::ScrollArea::vertical().id_salt("lib_pins").max_height(160.0).show(ui, |ui| {
                            egui::Grid::new("lib_pin_grid").num_columns(2).show(ui, |ui| {
                                for p in &d.pins {
                                    ui.small(&p.number);
                                    ui.small(&p.name);
                                    ui.end_row();
                                }
                            });
                        });
                    }).header_response.on_hover_text(i18n::tr("部品の説明の全文、モデルの出どころと限界、ピン表"));
                    // the buttons that change the part file, last: choosing a part and its value comes first
                    ui.horizontal_wrapped(|ui| {
                        if ui.small_button(i18n::tr("編集…")).on_hover_text(i18n::tr("この部品を部品作成の窓で開いて、ピン・部品の形・モデル・定格などを直します。保存すると書き換わります (名前を変えると別の部品として追加)")).clicked() {
                            edit_part = Some(d.clone());
                        }
                        if ui.small_button(i18n::tr("元にして作る…")).on_hover_text(i18n::tr("この部品のピン・記号・部品の形・モデル・定格を写した、新しい部品を作ります。同じパッケージ・同じピンの並びの部品を足すとき、型番・値・データシートだけ変えれば済みます。元の部品は変わりません")).clicked() {
                            base_part = Some(d.clone());
                        }
                        if ui.small_button(i18n::tr("1 ファイルで書き出す…")).on_hover_text(i18n::tr("ほかの人に渡すため、部品 (ピン・部品の形・モデル・定格・3D の形・メーカーの STEP・データシートの版と読んだ値) を 1 つの .ccpart ファイルにします。受け取った人は「部品を読み込む」で追加します。データシートの PDF は入りません")).clicked() {
                            export_part = Some(d.clone());
                        }
                        if let Some((s, _)) = member {
                            let own = part_lib::own_series::is_own(s);
                            let (label, tip) = if own {
                                ("シリーズを直す…", "自分で作ったこのシリーズの、型番の作り方・値の範囲・定格を直します")
                            } else {
                                ("元にシリーズを作る…", "このシリーズのパッドと本体を写して、別のメーカーや別の許容差のシリーズを作ります。型番の作り方と値の範囲を入れると、全部の値の部品がまとめてできます")
                            };
                            if ui.small_button(i18n::tr(label)).on_hover_text(i18n::tr(tip)).clicked() {
                                open_series = Some(s.series.clone());
                            }
                        }
                    });
                    let own_series = member.filter(|(s, _)| part_lib::own_series::is_own(s)).map(|(s, _)| s.series.clone());
                    if let Some(n) = own_series {
                        if self.lib.delete.as_deref() == Some(n.as_str()) {
                            ui.horizontal(|ui| {
                                ui.colored_label(crate::theme::error(), i18n::tr("本当に削除しますか?"));
                                if ui.small_button(i18n::tr("削除する")).on_hover_text(i18n::tr("このシリーズのファイルをライブラリのフォルダから消します。元に戻せません。回路図や基板に置いた部品は、そのまま残ります")).clicked() {
                                    delete_series = Some(n);
                                }
                                if ui.small_button(i18n::tr("やめる")).clicked() {
                                    self.lib.delete = None;
                                }
                            });
                        } else if ui.small_button(i18n::tr("シリーズを削除…")).on_hover_text(i18n::tr("自分で作ったこのシリーズを、全部の値ごとライブラリから消します (押したあとに、もう一度確かめます)")).clicked() {
                            self.lib.delete = Some(n);
                        }
                    } else if member.is_some() || family.is_some() || part_lib::drumfam::member(&d.name).is_some() {
                        // a bundled series is not a file in the library folder: there is nothing to delete (a capacitor family's
                        // part comes back from its table when a file of the same name is deleted)
                    } else if self.lib.delete.as_deref() == Some(d.name.as_str()) {
                        ui.horizontal(|ui| {
                            ui.colored_label(crate::theme::error(), i18n::tr("本当に削除しますか?"));
                            if ui.small_button(i18n::tr("削除する")).on_hover_text(i18n::tr("この部品のファイルをライブラリのフォルダから消します。元に戻せません。回路図や基板に置いた部品は、そのまま残ります")).clicked() {
                                delete_part = Some(d.name.clone());
                            }
                            if ui.small_button(i18n::tr("やめる")).clicked() {
                                self.lib.delete = None;
                            }
                        });
                    } else if ui.small_button(i18n::tr("削除…")).on_hover_text(i18n::tr("この部品を、ライブラリから消します (押したあとに、もう一度確かめます)。同梱の部品も消せて、消したものは、次に起動しても戻りません。回路図や基板に置いた部品は、そのまま残ります")).clicked() {
                        self.lib.delete = Some(d.name.clone());
                    }
                });
            }
            if let Some(name) = switch_to
                && let Some(k) = self.library.iter().position(|d| d.name.eq_ignore_ascii_case(&name))
            {
                self.choose_library_part(k);
            }
            if let Some(n) = delete_part {
                self.lib.delete = None;
                self.delete_library_part(&n);
            }
            if let Some(n) = open_series {
                self.open_series_form(&n);
            }
            if let Some(n) = delete_series {
                self.lib.delete = None;
                self.delete_own_series(&n);
            }
            if let Some(d) = export_part {
                self.export_part_bundle(&d);
            }
            if let Some(d) = edit_part {
                self.status = format!("{} を編集します。保存すると書き換わります", d.name);
                self.open_form(PartForm::from_def(&d));
            }
            if let Some(d) = base_part {
                self.status = i18n::trf!("{} を元に、新しい部品を作ります", d.name);
                self.open_form(PartForm::based_on(&d));
            }
            // the library folder in one row: read it again, or open it (where the parts are saved; the path is in the hover)
            let folder = self.lib.dir.display().to_string();
            let bar = crate::widgets::segment_row(ui, &[("再読み込み", None), ("フォルダを開く", None)]);
            if self.lit(bar[0].clone(), "再読み込み").on_hover_text(i18n::tr("ライブラリのフォルダを読み直します。ファイルを直接直したときや、部品のファイルをフォルダに置いたときに押します")).clicked() {
                self.reload_library();
            }
            if bar[1].clone().on_hover_text(i18n::trf!("部品を保存するフォルダを開きます: {folder}")).clicked() {
                self.open_library_folder();
            }
            for e in &self.lib.errors {
                ui.colored_label(crate::theme::error(), e);
            }
            });
        });
        if open_choose {
            self.open_choose(None);
        }
        if library_clicked {
            self.lib.open = !self.lib.open;
            if self.lib.open {
                self.basic_open = false;
            }
        }
        // (no part is made while the model of another is drawn)
        if self.in_desk {
            return;
        }
        // below the (closed by default) library list, outside it, so a newcomer can find them without opening anything
        // make or reuse a part: one bar (the parts library's own buttons, then the snippet pair that works on the selection)
        let has = self.has_selection();
        let bar = crate::widgets::segment_row(ui, &[("部品を作る…", None), ("選択を保存…", (!has).then_some("先に回路図で部品を選んでください")), ("スニペット…", None)]);
        let make = self.lit(bar[0].clone(), "＋ 部品を作る…").on_hover_text(i18n::tr("ライブラリにない部品を、データシートを見ながら自分で作って追加します (記号・部品の形・シミュレーションモデル・定格)。JSON や KiCad のファイルからの追加も、開いた窓の「読み込む…」からできます"));
        if make.clicked() {
            self.open_form(PartForm::default());
        }
        if bar[1].clone().on_hover_text(i18n::tr("選んだ部品・線・ラベルをファイル (スニペット) に保存します。電源回路やLED点灯回路など、よく使う部分を別の回路でも使えます")).clicked() {
            self.save_snippet_dialog();
        }
        if bar[2].clone().on_hover_text(i18n::tr("保存したスニペットを選んで、いまの回路の空いた所に置きます。部品番号は新しくなります。置いたあと、ドラッグで動かせます")).clicked() {
            self.load_snippet_dialog();
        }
        self.drafts_ui(ui);
        if let Some(end) = list_end {
            let used = ui.cursor().top() - end;
            ui.data_mut(|d| d.insert_temp(below_id, used));
        }
        if let Some(i) = chosen {
            self.choose_library_part(i);
        }
    }
}

fn lib_hover_ui(ui: &mut egui::Ui, d: &part_lib::PartDef) {
    ui.label(i18n::tr_text(&lib_hover(d)));
}

/// Tooltip of a library part: its description, then what its model leaves out.
pub(super) fn lib_hover(d: &part_lib::PartDef) -> String {
    let mut t = d.description.clone();
    if let Some(r) = d.ratings.as_ref().filter(|r| !r.is_empty()) {
        t.push_str("

");
        t.push_str(&r.summary());
        t.push_str("
(データシートの代表的な値。使う前に、必ずデータシートで確かめてください)");
    }
    if d.land_unverified {
        t.push_str("\n\nランドパターン: データシートの図面と照らし合わせていない概算です。基板にする前に、パッドの位置・大きさ・ピン番号を確かめてください (発注の準備のチェックも注意します)。");
    }
    if let Some(m) = &d.sim {
        let (origin, checks) = super::model_origin(&d.name, m);
        t.push_str("\n\n");
        t.push_str(super::origin_kind_text(origin.as_ref()));
        if let Some(c) = checks {
            t.push_str(&format!("\nデータシートとの比べ: {} 項目 (部品を選ぶと表が出ます)", c.rows.len()));
        }
    }
    if let Some(m) = &d.sim
        && !m.limits.is_empty() {
            t.push_str("\n\nこのモデルの限界 (実物との違い):");
            for l in &m.limits {
                t.push_str("\n・");
                t.push_str(l);
            }
        }
    t
}

/// How well the search `f` (lower case) matches a library part: 0 in its name, 1 in its category, pins, footprint or series (`others`),
/// 2 only in its description, None not at all. The list puts the better matches first.
fn match_rank(f: &str, name: &str, others: &[&str], description: &str) -> Option<u8> {
    let has = |t: &str| t.to_lowercase().contains(f);
    if has(name) {
        Some(0)
    } else if others.iter().any(|t| has(t)) {
        Some(1)
    } else {
        has(description).then_some(2)
    }
}

/// Is the part one value of a bundled series (shown as the series' one row)?
fn in_series(d: &PartDef) -> bool {
    part_lib::series::member(&d.name).is_some() || part_lib::capfamily::member(&d.name).is_some() || part_lib::drumfam::member(&d.name).is_some()
}

/// What the part lists need from the whole library, made once per library (it holds thousands of series values, and going through
/// all of them every frame made the panel slow: 23 ms a frame, so the value drum lagged).
pub(crate) struct LibIndex {
    /// The library it was made from: its reload count and length.
    key: (u64, usize),
    /// Per part: one value of a bundled series.
    in_series: Vec<bool>,
    /// Per part: its category ("その他" when it has none), and every category once, sorted.
    cat: Vec<String>,
    cats: Vec<String>,
    /// Per bundled series: its default value's part.
    series_defaults: Vec<Option<usize>>,
    /// Per bundled capacitor family (`part_lib::capfamily`): its default part.
    family_defaults: Vec<Option<usize>>,
    /// Per bundled one-drum series (`part_lib::drumfam::families`: resettable fuses, TVS diodes): its default part.
    drum_defaults: Vec<Option<usize>>,
    /// The parts not in a series.
    plain_count: usize,
    /// The library parts under the capacitor, diode and transistor cells, by family.
    families: Vec<(Kind, Vec<(&'static str, Vec<usize>)>)>,
}

impl LibIndex {
    fn new(library: &[PartDef], key: (u64, usize)) -> Self {
        let in_series: Vec<bool> = library.iter().map(in_series).collect();
        let cat: Vec<String> = library.iter().map(|d| if d.category.is_empty() { "その他".to_string() } else { d.category.clone() }).collect();
        let mut cats = cat.clone();
        cats.sort();
        cats.dedup();
        let by_name: std::collections::HashMap<&str, usize> = library.iter().enumerate().map(|(i, d)| (d.name.as_str(), i)).collect();
        let series_defaults = part_lib::series::all().map(|s| by_name.get(s.part_name(s.default_value()).as_str()).copied()).collect();
        let family_defaults: Vec<Option<usize>> = part_lib::capfamily::bundled().iter().map(|f| by_name.get(f.default.as_str()).copied()).collect();
        let drum_defaults: Vec<Option<usize>> = part_lib::drumfam::families().iter().map(|f| by_name.get(f.default.as_str()).copied()).collect();
        let plain_count = in_series.iter().filter(|x| !**x).count();
        let families = [Kind::Capacitor, Kind::Diode, Kind::Npn]
            .into_iter()
            .map(|k| {
                let names: &[&'static str] = match k {
                    Kind::Capacitor => &["積層セラミック", "電解", "高分子", "タンタル", "フィルム"],
                    Kind::Diode => &["整流・スイッチング", "ショットキー", "ツェナー"],
                    _ => &["NPN", "PNP", "MOSFET Nch", "MOSFET Pch"],
                };
                let groups = names
                    .iter()
                    // a capacitor family shows as its default part
                    .map(|f| (*f, (0..library.len()).filter(|&i| (!in_series[i] || family_defaults.contains(&Some(i))) && part_family(k, &library[i]) == Some(*f)).collect::<Vec<_>>()))
                    .filter(|(_, v)| !v.is_empty())
                    .collect::<Vec<_>>();
                (k, groups)
            })
            .filter(|(_, g)| !g.is_empty())
            .collect();
        Self { key, in_series, cat, cats, series_defaults, family_defaults, drum_defaults, plain_count, families }
    }
}

impl SchEditor {
    /// The library's index, made again when the library was read again or a part was added or removed.
    fn lib_index(&mut self) -> std::sync::Arc<LibIndex> {
        let key = (self.lib_rev, self.library.len());
        match &self.lib.index {
            Some(x) if x.key == key => x.clone(),
            _ => {
                let x = std::sync::Arc::new(LibIndex::new(&self.library, key));
                self.lib.index = Some(x.clone());
                x
            }
        }
    }
}

/// Tooltip of a series' row.
fn series_hover(s: &part_lib::series::SeriesDef) -> String {
    let mut t = i18n::trf!("{} {} の {}。{} の値から選べます (部品を選んで、下の欄に抵抗値を入れます)", s.maker, s.series, s.summary, s.range_text());
    if !s.quality.is_empty() {
        t.push_str(&i18n::trf!("\n品質: {}", s.quality.join("・")));
    }
    t.push_str(&format!("\n\n{}", s.checked));
    t
}

/// Tooltip of a capacitor family's row.
fn family_hover(f: &part_lib::capfamily::Family) -> String {
    let v = f.voltages();
    i18n::trf!(
        "{} {} ({} {})。{} 個の型番から、耐圧 ({}〜{})・容量・大きさを選べます (部品を選んで、下の欄で切り替えます)",
        f.maker,
        f.series,
        f.kind,
        f.feature,
        f.members.len(),
        part_lib::capfamily::volt_text(v.first().copied().unwrap_or(0.0)),
        part_lib::capfamily::volt_text(v.last().copied().unwrap_or(0.0))
    )
}

/// Tooltip of a one-drum series' row (resettable fuses, TVS diodes).
fn drum_hover(f: &part_lib::drumfam::Family) -> String {
    i18n::trf!("{} {} ({}、{})。{} 個の型番から、{} を選べます (部品を選んで、下の欄で切り替えます)", f.maker, f.series, i18n::tr_dyn(&f.kind), f.size, f.members.len(), i18n::tr_dyn(&f.range))
}

/// The one drum of a one-drum series' part on the library card (a resettable fuse's hold current, a TVS's stand-off voltage).
/// Returns the part number to switch to.
fn drum_family_ui(ui: &mut egui::Ui, f: &part_lib::drumfam::Family, m: &part_lib::drumfam::Member) -> Option<String> {
    ui.add(egui::Label::new(egui::RichText::new(format!("{} {} {} {}", f.maker, f.series, i18n::tr_dyn(&f.kind), f.size)).small()).wrap());
    let id = ui.make_persistent_id(("series_drum", &f.series));
    let labels: Vec<String> = f.members.iter().map(|x| x.label.clone()).collect();
    let usable = vec![true; labels.len()];
    let mut i = f.members.iter().position(|x| x.name == m.name).unwrap_or(0);
    ui.vertical(|ui| {
        ui.small(i18n::tr(f.drum));
        // as wide as its longest row needs (a TVS's "12 V (クランプ 19.9 V)"), within the panel
        let font = egui::TextStyle::Body.resolve(ui.style());
        let need = labels.iter().map(|l| ui.painter().layout_no_wrap(l.clone(), font.clone(), egui::Color32::WHITE).size().x).fold(0.0f32, f32::max) + 24.0;
        crate::widgets::drum(ui, id, &labels, &usable, &mut i, need.clamp(150.0, ui.available_width())).on_hover_text(i18n::tr(f.drum_tip));
    });
    f.members.get(i).map(|x| x.name.clone()).filter(|x| *x != m.name)
}

/// The voltage, capacitance and case of a capacitor family's part on the library card. Returns the part number to switch to: a
/// voltage the capacitance is not made at goes to the nearest capacitance there, in the same case if it has one.
fn cap_family_ui(ui: &mut egui::Ui, f: &part_lib::capfamily::Family, m: &part_lib::capfamily::Member, description: &str) -> Option<String> {
    use part_lib::capfamily::{cap_text, volt_text};
    let mut to = None;
    ui.add(egui::Label::new(egui::RichText::new(format!("{} {} {}", f.maker, f.series, f.feature)).small()).wrap()).on_hover_text(description);
    // three drums like a series' value: the voltage, the capacitance and the case. They keep their own choice, so a turn to one the
    // family does not make leaves the part as it was (the drum stays there, the row faint, until it is turned on); they start again
    // from the part when the part changes from elsewhere.
    let id = ui.make_persistent_id(("cap_drum", &f.series));
    let volts = f.voltages();
    let caps = f.all_caps();
    let sizes = f.all_sizes();
    let film = f.kind == "フィルム";
    // (a leaded ceramic capacitor: its sizes read like a film capacitor's, "5: 2.5×6×4")
    let leaded = f.kind == "積層セラミック" && sizes.iter().any(|s| s.contains(": "));
    type Sel = (f64, f64, String, String);
    let mut sel: Sel = ui.data(|d| d.get_temp(id)).filter(|x: &Sel| x.3 == m.name).unwrap_or((m.volts, m.cap_uf, m.size.clone(), m.name.clone()));
    let mut vi = volts.iter().position(|&v| v == sel.0).unwrap_or(0);
    let mut ci = caps.iter().position(|&c| c == sel.1).unwrap_or(0);
    let mut si = sizes.iter().position(|s| *s == sel.2).unwrap_or(0);
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.small(i18n::tr("耐圧"));
            let labels: Vec<String> = volts.iter().map(|&v| volt_text(v)).collect();
            let usable: Vec<bool> = volts.iter().map(|&v| f.caps(v).contains(&caps[ci])).collect();
            crate::widgets::drum(ui, id.with("volts"), &labels, &usable, &mut vi, 64.0)
                .on_hover_text(i18n::tr("定格電圧。かかる電圧より 2 割以上高いものを選びます (タンタルは定格の半分までで使うのが推奨)。薄い行は、いまの容量では作られていない耐圧。ホイール・上下のドラッグ・上下の行のクリックで回します"));
        });
        ui.vertical(|ui| {
            ui.small(i18n::tr("容量"));
            let labels: Vec<String> = caps.iter().map(|&c| cap_text(c)).collect();
            let usable: Vec<bool> = caps.iter().map(|&c| f.caps(volts[vi]).contains(&c)).collect();
            crate::widgets::drum(ui, id.with("caps"), &labels, &usable, &mut ci, 84.0)
                .on_hover_text(if film || f.kind == "高分子" { i18n::tr("容量。薄い行は、いまの耐圧では作られていない容量") } else { i18n::tr("容量。E6 (1・1.5・2.2・3.3・4.7・6.8) の値です。薄い行は、いまの耐圧では作られていない容量") });
        });
        if sizes.len() > 1 {
            ui.vertical(|ui| {
                ui.small(if film || leaded { i18n::tr("足の間隔: 大きさ") } else { i18n::tr("大きさ") });
                let made: Vec<&str> = f.cases(volts[vi], caps[ci]).iter().map(|x| x.size.as_str()).collect();
                let usable: Vec<bool> = sizes.iter().map(|s| made.contains(&s.as_str())).collect();
                let tip = if leaded {
                    i18n::tr("足の間隔と、本体の厚さ × 高さ × 長さ (mm)。「2.5: 2.5×6×4」は間隔 2.5 mm で、ブレッドボードの隣の穴に挿せます。薄い行は、いまの耐圧と容量では作られていない大きさ")
                } else if f.kind == "積層セラミック" {
                    i18n::tr("ケースの大きさ (インチ (メートル))。同じ耐圧と容量でも、大きいほど直流電圧で容量が減りにくくなります (温度補償用 C0G・CH は減りません)。薄い行は、いまの耐圧と容量では作られていない大きさ")
                } else if film {
                    i18n::tr("足の間隔と、箱の厚さ × 高さ × 長さ (mm)。「7.5: 3×8×10」は間隔 7.5 mm。同じ耐圧と容量でも、間隔が狭いほど電圧の速い変化 (dV/dt) に強く、大きい箱ほど熱が逃げます。薄い行は、いまの耐圧と容量では作られていない大きさ")
                } else {
                    i18n::tr("ケースの大きさ。同じ耐圧と容量でも、大きいほど ESR が低くリップル電流を多く流せます。薄い行は、いまの耐圧と容量では作られていない大きさ")
                };
                crate::widgets::drum(ui, id.with("sizes"), &sizes, &usable, &mut si, if film || leaded { 132.0 } else { 100.0 }).on_hover_text(tip);
            });
        }
    });
    // the drums show the value, and a choice the family does not make only the yellow frame of its drum (the drum's hover says
    // what the faint rows are)
    let (v, c) = (volts[vi], caps[ci]);
    let size = sizes.get(si).cloned().unwrap_or_default();
    if (v, c) != (sel.0, sel.1) || size != sel.2 {
        // a turn of the voltage or capacitance keeps the case if it is made there; a turn of the case goes only to that case
        let x = if (v, c) != (sel.0, sel.1) { cap_family_pick(f, m, &size, v, c) } else { f.cases(v, c).iter().find(|x| x.size == size).map(|x| x.name.clone()).filter(|x| *x != m.name) };
        sel = (v, c, size, m.name.clone());
        if let Some(x) = x {
            // the part becomes `x` next frame: the drums stay where they are
            sel.3 = x.clone();
            to = Some(x);
        }
    }
    ui.data_mut(|d| d.insert_temp(id, sel));
    to
}

/// The part a turn of the voltage or capacitance drum goes to: the member of that voltage and capacitance, in the case asked if
/// it is made in it (else the nearest case); None for a pair the family does not make or the part it already is.
fn cap_family_pick(f: &part_lib::capfamily::Family, m: &part_lib::capfamily::Member, size: &str, volts: f64, cap_uf: f64) -> Option<String> {
    if !f.caps(volts).contains(&cap_uf) {
        return None;
    }
    f.nearest(volts, cap_uf, size).map(|x| x.name.clone()).filter(|x| *x != m.name)
}

/// What a quality mark means, for its tooltip.
fn quality_tip(q: &str) -> &'static str {
    if q.starts_with("AEC-Q200") {
        "AEC-Q200: 車載用の受動部品の信頼性試験の規格。温度サイクル・湿度・はんだ付けなどの試験を通った品です。Grade は試験の温度の範囲で、Grade 0 は −50〜150 ℃、Grade 1 は −40〜125 ℃。メーカーは歩留まりを公開しないので、品質を比べる目安のひとつになります"
    } else if q.contains("硫化") {
        "耐硫化: 硫黄を含む空気で電極が腐って断線する故障を防いだ品です"
    } else {
        "データシートに書かれた品質の印です"
    }
}

/// The value of a series part on the library card: a drum roll of three wheels, the significant figures (E24, or E24 and E96), the
/// decade (×10 … ×1M, as the colour code reads it) and the size (the series of its line, `series::siblings`), with a field to type
/// the value for those who know it. The part number is on the card's top line only. Returns the part to switch to.
fn series_value_ui(ui: &mut egui::Ui, s: &part_lib::series::SeriesDef, now: f64, text: &mut String) -> Option<String> {
    series_value_drums(ui, s, now, text).map(|(x, v)| x.part_name(v))
}

fn series_value_drums(ui: &mut egui::Ui, s: &part_lib::series::SeriesDef, now: f64, text: &mut String) -> Option<(&'static part_lib::series::SeriesDef, f64)> {
    use part_lib::series::{compose, decade_label, mantissas, ohms_text, split};
    let here = part_lib::series::by_name(&s.series)?;
    let mut switch = None;
    if !s.list.is_empty() {
        // a series made only in listed values (ROHM GMR50, 5 mΩ to 220 mΩ): a button for each instead of the drums, and one for
        // each size of its line (another size keeps the value if it is made there, else goes to the nearest)
        let sizes = part_lib::series::siblings(s);
        if sizes.len() > 1 {
            ui.horizontal_wrapped(|ui| {
                ui.small(i18n::tr("大きさ"));
                for x in sizes {
                    let on = x.series == s.series;
                    let tip = i18n::trf!("{} ({} W)。値は {}", x.series, x.p_max, x.range_text());
                    if ui.selectable_label(on, x.size_label()).on_hover_text(tip).clicked()
                        && !on
                        && let Some((v, _)) = x.nearest(now)
                    {
                        switch = Some((x, v));
                        *text = ohms_text(v);
                    }
                }
            });
        }
        ui.horizontal_wrapped(|ui| {
            for v in s.values() {
                let on = (v / now - 1.0).abs() < 1e-9;
                if ui.selectable_label(on, format!("{}Ω", ohms_text(v))).on_hover_text(s.part_name(v)).clicked() && !on {
                    switch = Some((here, v));
                    *text = ohms_text(v);
                }
            }
        })
        .response
        .on_hover_text(i18n::trf!("{} は E 系列でなく、データシートの表の {} だけです", s.series, s.range_text()));
        for q in &s.quality {
            ui.small(egui::RichText::new(i18n::trf!("品質: {}", q)).color(crate::theme::info())).on_hover_text(i18n::tr_dyn(quality_tip(q)));
        }
        return switch;
    }
    // the drums of a line share one place, so a turn of the size keeps the figures and the decade
    let sizes = part_lib::series::siblings(s);
    let line = if s.line.is_empty() { s.series.clone() } else { format!("{} {}", s.maker, s.line) };
    let id = ui.make_persistent_id(("series_drum", &line));
    // the drums keep their own (figures, decade, size): a turn to a value or size not made leaves the part as it was, and the
    // drum stays there (its frame yellow) until it is turned on. They start again from the part when the part changes from elsewhere.
    let (m_now, d_now) = split(now);
    type Sel = (u16, i32, String, String, f64);
    let mut sel: Sel = ui.data(|d| d.get_temp(id)).filter(|x: &Sel| x.3 == s.series && x.4 == now).unwrap_or((m_now, d_now, s.series.clone(), s.series.clone(), now));
    let fine_id = id.with("fine");
    // a series made only in E24 (KOA CF) has no fine values to offer
    let has_e96 = s.values.sets.iter().any(|x| x == "E96");
    let mut fine = has_e96 && (ui.data(|d| d.get_temp::<bool>(fine_id)).unwrap_or(false) || !part_lib::series::E24.contains(&sel.0));
    let figures = mantissas(fine);
    let decades = s.decades();
    let mut mi = figures.iter().position(|&m| m >= sel.0).unwrap_or(figures.len() - 1);
    let mut di = decades.iter().position(|&d| d == sel.1).unwrap_or(0);
    let mut si = sizes.iter().position(|x| x.series == sel.2).unwrap_or(0);
    let turned = |si: usize| sizes.get(si).copied().unwrap_or(here);
    ui.horizontal(|ui| {
        let at = turned(si);
        let labels: Vec<String> = figures.iter().map(|&m| trim_figure(m)).collect();
        let usable: Vec<bool> = figures.iter().map(|&m| at.makes(compose(m, sel.1))).collect();
        crate::widgets::drum(ui, id.with("figures"), &labels, &usable, &mut mi, 58.0)
            .on_hover_text(i18n::tr("有効数字 (カラーコードの 1・2 本目、E96 なら 3 本目まで)。薄い行は、この大きさでは作られていない値。ホイール・上下のドラッグ・上下の行のクリックで回します"));
        let labels: Vec<String> = decades.iter().map(|&d| decade_label(d)).collect();
        let usable: Vec<bool> = decades.iter().map(|&d| at.makes(compose(figures[mi], d))).collect();
        crate::widgets::drum(ui, id.with("decades"), &labels, &usable, &mut di, 64.0)
            .on_hover_text(i18n::trf!("桁 (カラーコードの乗数の帯)。有効数字 × 桁 が抵抗値です。薄い行は作られていない値 ({})", at.range_text()));
        if sizes.len() > 1 {
            let v = compose(figures[mi], decades[di]);
            let labels: Vec<String> = sizes.iter().map(|x| x.size_label()).collect();
            let usable: Vec<bool> = sizes.iter().map(|x| x.makes(v)).collect();
            let width = if labels.iter().any(|l| l.len() > 5) { 80.0 } else { 64.0 };
            crate::widgets::drum(ui, id.with("sizes"), &labels, &usable, &mut si, width).on_hover_text(i18n::trf!(
                "大きさ ({})。同じ値でも、大きいほど電力を多く流せます (いまは {} W)。薄い行は、その大きさでは作られていない値",
                sizes.iter().map(|x| x.series.as_str()).collect::<Vec<_>>().join("・"),
                turned(si).p_max
            ));
        }
        let v = compose(figures[mi], decades[di]);
        if let Some(bands) = turned(si).outline.as_ref().and_then(|o| o.color_code.as_ref()).and_then(|c| c.bands_for(v))
            && turned(si).makes(v)
        {
            ui.vertical(|ui| color_code_ui(ui, &bands));
        }
    });
    // E96 turned off on a value that only E96 has: the nearest E24 value
    let mut figure = figures[mi];
    if !fine && !part_lib::series::E24.contains(&figure) {
        figure = *part_lib::series::E24.iter().min_by_key(|&&x| (x as i32 - figure as i32).abs()).unwrap_or(&100);
    }
    let at = turned(si);
    let picked = (figure, decades[di], at.series.clone());
    let v = compose(picked.0, picked.1);
    if (picked.0, picked.1, &picked.2) != (sel.0, sel.1, &sel.2) {
        sel = (picked.0, picked.1, picked.2, s.series.clone(), now);
        if at.makes(v) && ((v / now - 1.0).abs() > 1e-9 || at.series != s.series) {
            switch = Some((at, v));
            *text = ohms_text(v);
            // the part becomes `v` of `at` next frame: the drums stay where they are
            sel.3 = at.series.clone();
            sel.4 = v;
        }
    }
    ui.data_mut(|d| d.insert_temp(id, sel));
    // typing the value: for those who know it; E96 beside it, short
    ui.horizontal(|ui| {
        ui.small(i18n::tr("値を打つ"));
        ui.add(egui::TextEdit::singleline(text).desired_width(70.0))
            .on_hover_text(i18n::trf!("{} の値を入れると、その型番に切り替わります (例: 4.7k、4k7、220、1M)", s.range_text()));
        if has_e96 && ui.checkbox(&mut fine, "E96").on_hover_text(i18n::tr("細かい値: 有効数字のドラムに E96 (1 桁に 96 個、±1 % の抵抗によくある並び) も入れます。外すと E24 (1 桁に 24 個) だけ")).changed() {
            ui.data_mut(|d| d.insert_temp(fine_id, fine));
        }
    });
    match part_lib::series::parse_ohms(text) {
        None => {
            if !text.trim().is_empty() {
                ui.colored_label(crate::theme::warn(), i18n::tr("値を読めません。4.7k・4k7・220・1M のように書いてください"));
            }
        }
        Some(v) => match s.nearest(v) {
            Some((x, true)) => {
                if switch.is_none() && (x / now - 1.0).abs() > 1e-9 {
                    switch = Some((here, x));
                }
            }
            _ => {
                ui.colored_label(crate::theme::warn(), i18n::trf!("{} は {} にありません。近い値:", ohms_text(v), s.series));
                let (lo, hi) = s.neighbours(v);
                ui.horizontal(|ui| {
                    for x in [lo, hi].into_iter().flatten() {
                        if ui.small_button(ohms_text(x)).on_hover_text(s.part_name(x)).clicked() {
                            *text = ohms_text(x);
                            switch = Some((here, x));
                        }
                    }
                });
            }
        },
    }
    for q in &s.quality {
        ui.small(egui::RichText::new(i18n::trf!("品質: {}", q)).color(crate::theme::info())).on_hover_text(i18n::tr_dyn(quality_tip(q)));
    }
    switch
}

/// The colour bands of the value: a swatch for each, then their names ("赤 赤 茶 金").
fn color_code_ui(ui: &mut egui::Ui, bands: &[pcb_core::body::BandColor]) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        for b in bands {
            let (r, _) = ui.allocate_exact_size(egui::vec2(9.0, 15.0), egui::Sense::hover());
            let [cr, cg, cb] = b.rgb();
            ui.painter().rect_filled(r, 1.0, egui::Color32::from_rgb(cr, cg, cb));
            ui.painter().rect_stroke(r, 1.0, egui::Stroke::new(0.5, egui::Color32::from_gray(90)), egui::StrokeKind::Inside);
        }
        ui.add_space(4.0);
        let names: Vec<String> = bands.iter().map(|b| i18n::tr_dyn(b.name())).collect();
        ui.small(names.join(" ")).on_hover_text(i18n::tr("カラーコード (左から): 有効数字の帯、乗数の帯、少し離れて許容差の帯。黒 0・茶 1・赤 2・橙 3・黄 4・緑 5・青 6・紫 7・灰 8・白 9、乗数の金は ×0.1・銀は ×0.01、許容差の金は ±5 %・茶は ±1 %"));
    });
}

/// 470 → "4.7", 102 → "1.02", 100 → "1.0": the figures as the E series write them.
fn trim_figure(m: u16) -> String {
    let s = format!("{}.{:02}", m / 100, m % 100);
    if m.is_multiple_of(10) { s[..s.len() - 1].to_string() } else { s }
}


/// One row of the basic parts list: a small picture of the symbol, then the name.
/// One cell of the basic parts' grid: the symbol and the name, filled when it is the part being placed. `menu`: a small down arrow at the
/// right end, for a kind that opens a menu of its library kinds.
fn palette_cell(ui: &mut egui::Ui, width: f32, kind: Kind, text: &str, selected: bool, menu: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, 26.0), egui::Sense::click());
    if ui.is_rect_visible(rect) {
        let v = ui.visuals();
        let fill = if selected {
            v.selection.bg_fill
        } else if resp.hovered() {
            v.widgets.hovered.weak_bg_fill
        } else {
            egui::Color32::TRANSPARENT
        };
        ui.painter().rect_filled(rect, 4, fill);
        let color = if selected { v.selection.stroke.color } else { v.text_color() };
        let pic = egui::Rect::from_min_size(rect.min + egui::vec2(2.0, 2.0), egui::vec2(34.0, 22.0));
        super::symbols::paint_kind_preview(ui.painter(), pic, kind, color);
        let font = egui::TextStyle::Button.resolve(ui.style());
        let room = rect.right() - pic.right() - if menu { 20.0 } else { 6.0 };
        let mut galley = ui.painter().layout_no_wrap(text.to_owned(), font.clone(), color);
        if galley.size().x > room {
            galley = ui.painter().layout_no_wrap(text.to_owned(), egui::FontId::new(font.size - 2.0, font.family.clone()), color);
        }
        ui.painter().galley(egui::pos2(pic.right() + 4.0, rect.center().y - galley.size().y / 2.0), galley, color);
        if menu {
            let c = egui::pos2(rect.right() - 9.0, rect.center().y);
            ui.painter().add(egui::Shape::convex_polygon(vec![c + egui::vec2(-4.0, -2.0), c + egui::vec2(4.0, -2.0), c + egui::vec2(0.0, 3.0)], color.gamma_multiply(0.7), egui::Stroke::NONE));
        }
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

impl SchEditor {
    /// The parts half made and the ones saved last, under the part buttons (nothing while there are none).
    fn drafts_ui(&mut self, ui: &mut egui::Ui) {
        let k = &self.part_drafts;
        // a part deleted or renamed since is not offered
        let recent: Vec<String> = k.recent.iter().filter(|n| self.library.iter().any(|d| d.name == **n)).cloned().collect();
        if k.drafts.is_empty() && recent.is_empty() {
            return;
        }
        let label = if k.drafts.is_empty() { i18n::tr("最近作った部品…").to_string() } else { i18n::trf!("作りかけの部品 ({})…", k.drafts.len()) };
        let (drafts, asked) = (k.drafts.clone(), k.asked.clone());
        let (mut open, mut remove, mut edit) = (None, None, None);
        // (stays open on a click inside: × asks once more in its place)
        let stay = egui::containers::menu::MenuConfig::new().close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside);
        egui::containers::menu::MenuButton::new(label).config(stay).ui(ui, |ui| {
            egui::ScrollArea::vertical().max_height(420.0).show(ui, |ui| {
                if !drafts.is_empty() {
                    ui.label(egui::RichText::new(i18n::tr("作りかけ")).small().weak());
                }
                for d in &drafts {
                    ui.horizontal(|ui| {
                        let sure = asked.as_deref() == Some(d.id.as_str());
                        if ui.small_button(if sure { i18n::tr("消す") } else { "×" }).on_hover_text(if sure { i18n::tr("もう一度押すと、この作りかけを消します (元に戻せません)") } else { i18n::tr("この作りかけを消します (もう一度確かめます)") }).clicked() {
                            remove = Some((d.id.clone(), sure));
                        }
                        let name = if d.name.is_empty() { i18n::tr("(名前なし)") } else { d.name.as_str() };
                        let age = i18n::tr_dyn(&crate::autosave::age_text(d.saved_at)).to_string();
                        if ui.button(format!("{name}  —  {age}")).on_hover_text(i18n::tr("続きから開きます。入れた値・ピン・パッド・モデル・値の出どころの印が戻り、データシートの PDF も、同じ場所にあれば開き直します")).clicked() {
                            open = Some(d.id.clone());
                            ui.close();
                        }
                    });
                }
                if !recent.is_empty() {
                    ui.label(egui::RichText::new(i18n::tr("最近作った部品 (ライブラリに保存済み)")).small().weak());
                }
                for n in &recent {
                    if ui.button(n).on_hover_text(i18n::tr("この部品を編集します。保存すると書き換わります")).clicked() {
                        edit = Some(n.clone());
                        ui.close();
                    }
                }
            });
        })
        .0
        .on_hover_text(i18n::tr("部品を作る窓は、閉じても中身が残ります。ここから続きを開けます。最近作った部品を直すこともできます"));
        match remove {
            Some((id, true)) => self.part_drafts.remove(&id),
            Some((id, false)) => self.part_drafts.asked = Some(id),
            None => {}
        }
        if let Some(id) = open {
            self.resume_form(&id);
        }
        if let Some(n) = edit {
            self.edit_part_in_form(&n);
        }
    }
}

#[cfg(test)]
mod drum_tests {
    #[test]
    fn the_figures_read_as_the_e_series_write_them() {
        assert_eq!(super::trim_figure(470), "4.7");
        assert_eq!(super::trim_figure(100), "1.0");
        assert_eq!(super::trim_figure(102), "1.02");
        assert_eq!(super::trim_figure(976), "9.76");
    }

    // Found by a usability test (2026-11-19): "555" listed three electrolytics (a ripple current of 555 mA in their descriptions)
    // among the timer. They still match, after it.
    #[test]
    fn a_name_match_comes_before_a_description_match() {
        assert_eq!(super::match_rank("555", "NE555", &["タイマー"], "タイマー IC"), Some(0));
        assert_eq!(super::match_rank("555", "UPW1C221MPD", &["電解コンデンサ"], "許容リップル電流 555 mA rms"), Some(2));
        assert_eq!(super::match_rank("dip-8", "LM358", &["オペアンプ", "DIP-8_W7.62"], ""), Some(1));
        assert_eq!(super::match_rank("555", "LM358", &[], "op amp"), None);
    }
}

#[cfg(test)]
mod cap_family_tests {
    use super::*;

    /// The capacitor families made from their tables show as one row each (in the list and under the capacitor cell), and their
    /// card draws with the part's voltage, capacitance and case.
    #[test]
    fn a_capacitor_family_is_one_row_with_its_voltage_capacitance_and_case() {
        let mut e = SchEditor::default();
        let index = LibIndex::new(&e.library, (0, e.library.len()));
        let in_family = |i: usize| part_lib::capfamily::member(&e.library[i].name).is_some();
        let members = (0..e.library.len()).filter(|&i| in_family(i)).count();
        assert!(members > 800, "{members} capacitor family parts");
        assert!(index.family_defaults.iter().all(|d| d.is_some()), "every family's default part is in the library");
        // under the capacitor cell: only the families' default parts
        let (_, groups) = index.families.iter().find(|(k, _)| *k == Kind::Capacitor).expect("capacitor families");
        for (_, ids) in groups {
            for &i in ids.iter().filter(|&&i| in_family(i)) {
                assert!(index.family_defaults.contains(&Some(i)), "{}", e.library[i].name);
            }
        }
        let k = e.library.iter().position(|d| d.name == "T491B106K016AT").expect("a T491 part");
        e.lib.open = true;
        e.basic_open = false;
        e.choose_library_part(k);
        let ctx = egui::Context::default();
        crate::startup::install_japanese_font(&ctx);
        let mut width = 0.0;
        let mut out = ctx.run_ui(egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 900.0))), ..Default::default() }, |ui| {
            width = egui::Panel::left("sch_tools").default_size(crate::PANEL_WIDTH).show(ui, |ui| e.side_panel(ui)).response.rect.width();
        });
        out.textures_delta.clear();
        // the family's row in the opened category ("T491 タンタル … 16V 10µF ◎") ends in "…" rather than widening the panel
        assert!(width <= crate::PANEL_WIDTH + 0.5, "the panel grew to {width}");
        let (f, m) = part_lib::capfamily::member("T491B106K016AT").unwrap();
        assert_eq!((m.volts, m.cap_uf), (16.0, 10.0));
        assert!(f.cases(16.0, 10.0).iter().any(|x| x.name == "T491B106K016AT"));
        // the drums: a pair the family makes goes to that part in the same case if there is one, a pair it does not make nowhere
        assert_eq!(cap_family_pick(f, m, &m.size, 16.0, 10.0), None, "the part it is");
        let to = cap_family_pick(f, m, &m.size, 25.0, 4.7).expect("4.7 µF 25 V is made");
        let (_, x) = part_lib::capfamily::member(&to).unwrap();
        assert_eq!((x.volts, x.cap_uf), (25.0, 4.7));
        let big = *f.all_caps().last().unwrap();
        let low = f.voltages()[f.voltages().len() - 1];
        assert!(!f.caps(low).contains(&big) && cap_family_pick(f, m, &m.size, low, big).is_none(), "the largest capacitance at the highest voltage is not made");
    }

    /// The one-drum series (the resettable fuses Bel Fuse 0ZC… and Murata PRG…, the TVS diodes Bourns SMAJ and SMBJ, the
    /// Schottky rectifiers Vishay SS1x〜SS3x, the 600 V MOSFETs PANJIT PJx…NA60 by package) are one row each, and their card draws
    /// with the drum (a fuse's hold current, a TVS's stand-off voltage, a rectifier's reverse voltage, a MOSFET's current) in the
    /// panel's width.
    #[test]
    fn a_one_drum_series_is_one_row_with_its_drum() {
        let mut e = SchEditor::default();
        let index = LibIndex::new(&e.library, (0, e.library.len()));
        assert!(index.drum_defaults.iter().all(|d| d.is_some()), "every series' default part is in the library");
        let members = e.library.iter().filter(|d| part_lib::drumfam::member(&d.name).is_some()).count();
        // (every member of every series is in the library, once)
        assert_eq!(members, part_lib::drumfam::families().iter().map(|f| f.members.len()).sum::<usize>());
        assert!(members > 900, "{members}");
        // the members are not plain rows: the list shows one row per series
        assert!(e.library.iter().enumerate().filter(|(_, d)| part_lib::drumfam::member(&d.name).is_some()).all(|(i, _)| index.in_series[i]));
        for part in ["0ZCJ0050FF2G", "SMAJ12CA", "SS26", "PJD1NA60A", "BZT52C5V1", "BZX84C12", "SMF12A", "B540C", "BCP56-16", "BC849C", "US1M", "MB6S", "TB007-508-24BE", "PBD-2.54-2x20", "3296W-1-103LF", "APT1608SURCK", "MM5Z5V1", "CDSOD323-T05", "AMS1117-3.3", "AP2112K-3.3", "MC78M05", "2227MC-28-06", "BH-40RG", "EDS110SZ"] {
            let k = e.library.iter().position(|d| d.name == part).expect("the part");
            e.lib.open = true;
            e.basic_open = false;
            e.choose_library_part(k);
            let ctx = egui::Context::default();
            crate::startup::install_japanese_font(&ctx);
            let mut width = 0.0;
            let mut out = ctx.run_ui(egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 900.0))), ..Default::default() }, |ui| {
                width = egui::Panel::left("sch_tools").default_size(crate::PANEL_WIDTH).show(ui, |ui| e.side_panel(ui)).response.rect.width();
            });
            out.textures_delta.clear();
            assert!(width <= crate::PANEL_WIDTH + 0.5, "{part}: the panel grew to {width}");
        }
    }
}

#[cfg(test)]
mod draft_tests {
    use super::*;

    /// Where a text is drawn (the first one that starts with it).
    fn text_at(shapes: &[egui::epaint::ClippedShape], text: &str) -> Option<egui::Pos2> {
        fn find(s: &egui::Shape, text: &str) -> Option<egui::Pos2> {
            match s {
                egui::Shape::Text(t) if t.galley.text().starts_with(text) => Some(t.visual_bounding_rect().center()),
                egui::Shape::Vec(v) => v.iter().find_map(|s| find(s, text)),
                _ => None,
            }
        }
        shapes.iter().find_map(|c| find(&c.shape, text))
    }

    /// The window is closed on a part half made: it is in the list under the part buttons, a click there goes on with it, × twice
    /// removes it, and the panel does not grow.
    #[test]
    fn a_closed_form_is_opened_again_from_the_list() {
        let dir = std::env::temp_dir().join(format!("ccad-drafts-click-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut e = SchEditor::default();
        e.part_drafts.use_dir(dir.clone());
        let ctx = egui::Context::default();
        crate::startup::install_japanese_font(&ctx);
        // one frame of the panel alone, with a click or not; what was drawn
        let frame = |e: &mut SchEditor, events: Vec<egui::Event>| {
            let mut width = 0.0;
            let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 900.0))), events, ..Default::default() };
            let mut out = ctx.run_ui(input, |ui| {
                width = egui::Panel::left("sch_tools").default_size(crate::PANEL_WIDTH).show(ui, |ui| e.side_panel(ui)).response.rect.width();
            });
            out.textures_delta.clear();
            assert!(width <= crate::PANEL_WIDTH + 0.5, "the panel grew to {width}");
            out.shapes
        };
        let click = |e: &mut SchEditor, text: &str| {
            let mut shapes = vec![];
            // (a list that opens or shuts moves what is below it for some frames)
            for _ in 0..10 {
                shapes = frame(e, vec![]);
            }
            if text.is_empty() {
                return;
            }
            let pos = text_at(&shapes, text).unwrap_or_else(|| panic!("{text} is not drawn"));
            frame(e, vec![egui::Event::PointerMoved(pos)]);
            for pressed in [true, false] {
                frame(e, vec![egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() }]);
            }
            frame(e, vec![]);
        };
        click(&mut e, "部品を作る…");
        assert!(e.form.is_some());
        // the form settles in its first frames
        click(&mut e, "");
        e.form.as_mut().unwrap().name = "HALF1".into();
        e.put_form_away();
        assert!(e.form.is_none() && e.status.contains("HALF1"), "{}", e.status);
        click(&mut e, "作りかけの部品 (1)");
        click(&mut e, "HALF1");
        assert_eq!(e.form.as_ref().map(|f| f.name.as_str()), Some("HALF1"));
        // another part opened over it: the first is kept
        e.form.as_mut().unwrap().value = "5V".into();
        e.edit_part_in_form("2N3904");
        assert_eq!(e.part_drafts.drafts.len(), 1);
        e.put_form_away();
        assert_eq!(e.part_drafts.drafts.len(), 1, "the opened part was not changed");
        // a new sheet or a sample opened meanwhile: the part being made is kept, and so is the list
        let id = e.part_drafts.drafts[0].id.clone();
        e.resume_form(&id);
        e.form.as_mut().unwrap().value = "9V".into();
        e.new_file();
        assert!(e.form.is_none() && e.part_drafts.drafts.len() == 1);
        e.resume_form(&id);
        assert_eq!(e.form.as_ref().map(|f| f.value.as_str()), Some("9V"));
        e.put_form_away();
        click(&mut e, "作りかけの部品 (1)");
        click(&mut e, "×");
        assert_eq!(e.part_drafts.drafts.len(), 1, "asked first");
        click(&mut e, "消す");
        assert!(e.part_drafts.drafts.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod speed_tests {
    use super::*;

    /// How long a frame of the drawing panel takes with the library open and a series part on the card (the drum turns once a
    /// frame, so a slow frame is a slow drum). `cargo test -p app library_panel_frame_time -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn library_panel_frame_time() {
        let mut e = SchEditor::default();
        e.lib.open = true;
        e.basic_open = false;
        let k = e.library.iter().position(|d| part_lib::series::member(&d.name).is_some()).expect("a series part");
        e.choose_library_part(k);
        println!("library: {} parts", e.library.len());
        let ctx = egui::Context::default();
        let mut times = vec![];
        for _ in 0..30 {
            let t = std::time::Instant::now();
            let mut out = ctx.run_ui(egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 900.0))), ..Default::default() }, |ui| {
                egui::Panel::left("sch_tools").default_size(crate::PANEL_WIDTH).show(ui, |ui| e.side_panel(ui));
            });
            out.textures_delta.clear();
            times.push(t.elapsed().as_secs_f64() * 1000.0);
        }
        times.sort_by(f64::total_cmp);
        println!("panel frame: median {:.2} ms, worst {:.2} ms", times[15], times[29]);
        let t = std::time::Instant::now();
        for _ in 0..20 {
            e.choose_library_part(k);
        }
        println!("choose_library_part: {:.2} ms each", t.elapsed().as_secs_f64() * 1000.0 / 20.0);
    }
}
