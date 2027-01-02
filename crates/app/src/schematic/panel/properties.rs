//! The settings of the selected part (left panel and right-click window) and the advice shown under them.

use super::*;

impl SchEditor {
    /// The settings of what is selected, for the left panel's band and the right-click window (each says the part in its title).
    /// Top to bottom by how often it is used: the actions at a place that does not move with the kind of part, number and value
    /// with what changes the value, footprint and model, the advice, then the folded rest (unused pins, shops).
    pub(crate) fn panel_properties(&mut self, ui: &mut egui::Ui) {
        self.selection_actions(ui);
        self.label_net_ui(ui);
        self.port_editor_ui(ui);
        let mut open_sheet: Option<usize> = None;
        let mut place_companions: Option<usize> = None;
        // a part of several units (Q6): what this placement was before the panel, to carry an edit to its other units
        let before = match self.selected {
            Some(Sel::Comp(i)) => self.sch.components.get(i).filter(|c| c.unit().1 > 1).map(|c| (i, c.refdes.clone(), c.value.clone(), c.footprint.clone(), (c.dnp, c.maker.clone(), c.mpn.clone(), c.fields.clone()))),
            _ => None,
        };
        let mut next_unit: Option<usize> = None;
        let mut drop_field: Option<String> = None;
        let field_names = self.sch.field_names();
        if let Some(Sel::Comp(i)) = self.selected
            && i < self.sch.components.len() {
                let fresh = self.dc.as_ref().is_some_and(|d| d.signature == self.signature());
                let sub_rows: Vec<(String, String)> = self.sch.components[i].sub.as_ref().map(|s| self.sch.value_rows(s.sheet)).unwrap_or_default();
                let c = &mut self.sch.components[i];
                // the two things everyone edits first, aligned in one table
                let label_width = text_width(ui, i18n::tr("フットプリント"));
                let (has_refdes, has_value) = (!c.kind.is_power_symbol(), c.kind != Kind::Ground);
                if has_refdes || has_value {
                    egui::Grid::new(("part_main", i)).num_columns(2).min_col_width(label_width).spacing([8.0, 5.0]).show(ui, |ui| {
                        if has_refdes {
                            ui.label(i18n::tr("番号"));
                            ui.add(egui::TextEdit::singleline(&mut c.refdes).desired_width(f32::INFINITY)).on_hover_text(i18n::tr("部品番号 (R1、C2、U1 など)。同じ番号が2つあると、どちらかが解析やネットで区別できません"));
                            ui.end_row();
                        }
                        if has_value {
                            ui.label(i18n::tr("値"));
                            // how to find the value: at the end of the value's own row
                            if matches!(c.kind, Kind::Resistor | Kind::Capacitor | Kind::Inductor) {
                                ui.horizontal(|ui| {
                                    let name = i18n::tr("決め方…");
                                    let button = text_width(ui, name) + 2.0 * ui.spacing().button_padding.x + ui.spacing().item_spacing.x;
                                    ui.add(egui::TextEdit::singleline(&mut c.value).desired_width((ui.available_width() - button - 8.0).max(60.0))).on_hover_text(value_hint(c.kind));
                                    if ui.button(name).on_hover_text(i18n::tr("値の決め方: この部品の値を計算で決める窓を開きます (LEDの抵抗・分圧・フィルタなど)")).clicked() {
                                        self.wiz_open = true;
                                    }
                                });
                            } else {
                                ui.add(egui::TextEdit::singleline(&mut c.value).desired_width(f32::INFINITY)).on_hover_text(value_hint(c.kind));
                            }
                            ui.end_row();
                        }
                        // a part of several units (a dual op amp): which unit this placement draws, and the next one to place
                        if let Some(sym) = c.custom.as_mut().filter(|s| s.units() > 1) {
                            ui.label(i18n::tr("ユニット"));
                            ui.horizontal(|ui| {
                                let n = sym.units();
                                egui::ComboBox::from_id_salt(("unit", i))
                                    .selected_text(sch_core::CustomSymbol::unit_letter(sym.unit).to_string())
                                    .width(48.0)
                                    .show_ui(ui, |ui| {
                                        for u in 0..n {
                                            ui.selectable_value(&mut sym.unit, u, sch_core::CustomSymbol::unit_letter(u).to_string());
                                        }
                                    })
                                    .response
                                    .on_hover_text(i18n::tr("1 つの IC の中にある同じ回路 (デュアルのオペアンプの 1 つ目・2 つ目) のどれを、この記号で描くか。A に電源のピンがあります。番号は同じ (U1A・U1B) で、基板では 1 つの IC です"));
                                if ui
                                    .small_button(i18n::tr("次のユニットを置く"))
                                    .on_hover_text(i18n::tr("まだ置いていないユニット (U1B など) を右に置きます。同じ IC の中の回路なので、番号・値・足の形は同じになり、どれかを変えると全部が変わります"))
                                    .clicked()
                                {
                                    next_unit = Some(i);
                                }
                            });
                            ui.end_row();
                        }
                    });
                }
                if matches!(c.kind, Kind::Resistor | Kind::Capacitor | Kind::Inductor) {
                    let (first, rest) = match c.value.trim().split_once(char::is_whitespace) {
                        Some((f, r)) => (f.to_string(), format!(" {}", r.trim())),
                        None => (c.value.trim().to_string(), String::new()),
                    };
                    if let Some(cur) = parse_value(&first).filter(|v| *v > 0.0) {
                        // re-centre on the typed value unless the slider itself wrote it
                        if self.slider.as_ref().is_none_or(|(k, _, t)| *k != i || *t != c.value) {
                            self.slider = Some((i, cur, c.value.clone()));
                        }
                        let base = self.slider.as_ref().map_or(cur, |s| s.1);
                        // one decade each way (1/10 .. 10x): wide enough to explore, fine enough at full panel width
                        let span = 1.0;
                        let mut x = (cur / base).log10().clamp(-span, span);
                        // the values at the two ends sit beside the slider, so the range is readable; it gets the room they leave
                        let mut changed = false;
                        ui.horizontal(|ui| {
                            ui.small(format_value(base * 10f64.powf(-span)));
                            let high = format_value(base * 10f64.powf(span));
                            ui.spacing_mut().slider_width = (ui.available_width() - text_width(ui, &high) - ui.spacing().item_spacing.x - 8.0).max(60.0);
                            changed = ui
                                .add(egui::Slider::new(&mut x, -span..=span).show_value(false))
                                .on_hover_text(
                                    i18n::tr("ドラッグして値を動かします (中央 = 今の値)。動かせる範囲は今の値の 1/10 〜 10 倍で、両端の値を横に出しています。これより大きく変えたいときは、値の欄に直接打ちます。
下の「自動で再計算」をオンにすると、動かしながら波形や電圧が変わるのを見られます"),
                                )
                                .changed();
                            ui.small(high);
                        });
                        if changed {
                            let v = format_value(base * 10f64.powf(x));
                            c.value = format!("{v}{rest}");
                            self.slider = Some((i, base, c.value.clone()));
                        }
                        ui.horizontal_wrapped(|ui| {
                            ui.checkbox(&mut self.live, i18n::tr("自動で再計算")).on_hover_text(i18n::tr("オンにすると、値を動かすたびに、開いている解析 (DC / 過渡 / AC) をやり直します。重い回路ではオフにしてください"));
                            if self.live {
                                ui.checkbox(&mut self.live_ghost, i18n::tr("変える前の線を残す")).on_hover_text(i18n::tr("オンにすると、値を動かし始める前の波形・特性を、うすい線で残します。動かした後のこい線と重ねて、どう変わったかを比べられます。波形の「いまの波形を残す」で残した線は、これで置き換わります"));
                            }
                        });
                    }
                }
                if c.kind == Kind::Pot {
                    // the knob: how far it is turned, from pin 1 (0 %) to pin 3 (100 %)
                    let mut pos = sch_core::pot_position(&c.value) * 100.0;
                    // label, slider, value in one row; the slider gets what is left after the label and the value
                    // (a slider with its own value box and text measured wider than the room it was given, so the
                    // side panel grew a little every frame until it filled the window)
                    let mut changed = false;
                    ui.horizontal(|ui| {
                        ui.label(i18n::tr("つまみ"));
                        ui.spacing_mut().slider_width = (ui.available_width() - 60.0).max(60.0);
                        changed = ui
                            .add(egui::Slider::new(&mut pos, 0.0..=100.0).step_by(1.0).show_value(false))
                            .on_hover_text(i18n::tr("つまみを回す位置です。0 % で真ん中の足 (2 番) が 1 番の足の側に、100 % で 3 番の足の側に来ます。両端を電源と GND につなぐと、真ん中の足から 0 V〜電源の電圧を取り出せます (分圧)。値の欄の POS= と同じです"))
                            .changed();
                        ui.label(format!("{pos:.0} %"));
                    });
                    if changed {
                        c.value = sch_core::with_pot_position(&c.value, pos / 100.0);
                    }
                    if let Ok((total, _)) = sim_core::parse_part_value(&c.value) {
                        let (ra, rb) = sch_core::pot_split(total, pos / 100.0);
                        ui.small(i18n::trf!("1 番〜2 番: {}Ω　2 番〜3 番: {}Ω", format_value(ra), format_value(rb)));
                    }
                    ui.checkbox(&mut self.live, i18n::tr("自動で再計算")).on_hover_text(i18n::tr("オンにすると、値を動かすたびに、開いている解析 (DC / 過渡 / AC) をやり直します。重い回路ではオフにしてください"));
                }
                if matches!(c.kind, Kind::VSource | Kind::ISource) {
                    // read the form again when the text changed or another source was selected
                    let stale = self.src_form.as_ref().is_none_or(|(k, t, _)| *k != i || *t != c.value);
                    if stale {
                        self.src_form = Some((i, c.value.clone(), SourceForm::parse(&c.value)));
                    }
                    if let Some((_, text, form)) = self.src_form.as_mut() {
                        ui.separator();
                        if crate::source_form::show(ui, form, c.kind == Kind::ISource) {
                            match form.to_text() {
                                Ok(t) => {
                                    c.value = t.clone();
                                    *text = t;
                                }
                                Err(msg) => {
                                    ui.colored_label(crate::theme::error(), msg);
                                }
                            }
                        } else if let Err(msg) = form.to_text() {
                            ui.colored_label(crate::theme::error(), msg);
                        }
                    }
                }
                if let Kind::Header(n0) = c.kind {
                    // the header's shape: how many pins, one row or two, a header (male) or a socket (female). Kept in its footprint's
                    // name (`sch_core::header_footprint`), which the board and the prototype tab read; a footprint of another kind (a
                    // wire pad, chosen by hand) keeps its name, only the pins change
                    let n = part_group(ui, "shape", "形 (ピンの数・列・オスとメス)", "コネクタの形を決めます。基板パターンのフットプリント (パッドの並び) と、試作のタブの差し方も、この形になります。2 列は 1 2 / 3 4 … の順 (奇数が左の列、偶数が右の列) で、試作ではボードの横に置いてジャンパー線でつなぎます", |ui| {
                        let (rows0, socket0) = c.header_form();
                        let ours = c.footprint.is_empty() || c.footprint.starts_with("PinHeader_") || c.footprint.starts_with("PinSocket_");
                        let (mut n, mut rows, mut socket) = (n0, rows0, socket0);
                        ui.horizontal(|ui| {
                            ui.label(i18n::tr("ピンの数"));
                            ui.add(egui::DragValue::new(&mut n).range(1..=40)).on_hover_text(i18n::tr("ピンの本数 (1〜40)。減らすと、なくなったピンにつながっていた線は外れます"));
                        });
                        for (k, r) in crate::widgets::segment_bar(ui, &[("1 列", None), ("2 列", None)], Some(usize::from(rows == 2))).into_iter().enumerate() {
                            let tip = if k == 0 { "ピンが 1 列に並んだヘッダ (ブレッドボードに差せます)" } else { "ピンが 2 列に並んだヘッダ (ISP・JTAG・Raspberry Pi など。ピンの数は偶数)" };
                            if r.on_hover_text(i18n::tr(tip)).clicked() {
                                rows = (k + 1) as u8;
                            }
                        }
                        for (k, r) in crate::widgets::segment_bar(ui, &[("ピンヘッダ (オス)", None), ("ピンソケット (メス)", None)], Some(usize::from(socket))).into_iter().enumerate() {
                            let tip = if k == 0 { "ピンが立っているオスのコネクタ。ジャンパー線のメスやソケットを差します" } else { "穴が並んだメスのコネクタ (ピンソケット)。ほかの基板のピンヘッダや、モジュールを差します。高さは約 8.5 mm" };
                            if r.on_hover_text(i18n::tr(tip)).clicked() {
                                socket = k == 1;
                            }
                        }
                        // two rows take an even number of pins
                        if rows == 2 && n % 2 == 1 {
                            n = (n + 1).min(40);
                        }
                        if (n, rows, socket) != (n0, rows0, socket0) {
                            c.kind = Kind::Header(n);
                            // the symbol in two columns when two rows are chosen (a header of before keeps its one column until then)
                            if rows != rows0 {
                                c.two_columns = rows == 2;
                            }
                            if ours {
                                c.footprint = sch_core::header_footprint(n, rows, socket);
                            }
                            if !c.pin_names.is_empty() {
                                c.pin_names.resize(n as usize, String::new());
                            }
                        }
                        if !ours {
                            ui.label(egui::RichText::new(i18n::trf!("フットプリントは手で選んだ「{}」のままです (列とオス・メスは変わりません)", c.footprint)).small().color(crate::theme::warn()));
                        }
                        n
                    });
                    // headings, not folds, in this band: the band folds already (at most two levels, ui-rules.md)
                    part_group(ui, "pin_names", "ピンの名前 (信号名)", "ピンごとの名前を、記号のそばと基板のシルクに書きます (配線やネットは変わりません)。コネクタや端子台の各ピンが何の信号かを書いておくと、配線の間違いが減ります。空にすると、そのピンには名前を書きません", |ui| {
                        c.pin_names.resize(n as usize, String::new());
                        egui::Grid::new(("pin_names", i)).num_columns(2).spacing([8.0, 4.0]).show(ui, |ui| {
                            for k in 0..n as usize {
                                ui.label(format!("{}", k + 1));
                                ui.add(egui::TextEdit::singleline(&mut c.pin_names[k]).desired_width(f32::INFINITY)).on_hover_text(i18n::tr("このピンの名前 (F+、SA、GND など)"));
                                ui.end_row();
                            }
                        });
                        if c.pin_names.iter().all(|s| s.is_empty()) {
                            c.pin_names.clear();
                        }
                    });
                }
                // a switch's contact in a transient run: when it closes and opens, and how it bounces (sch_core::contact)
                if let Some((kind, _)) = sim_core::live_logic::switch_of(c) {
                    let (closes, opens) = if kind == sim_core::live_logic::InputKind::Slide { ("B へ", "A へ戻る") } else { ("閉じる", "開く") };
                    part_group(ui, "contact", "接点の動き (過渡解析)", "過渡解析の間に、接点を決めた時刻に動かします。本物の接点は、閉じたときも開いたときも 1 ms ほどばたつきます (チャタリング)。コイルを切る接点がばたつくと、そのたびに逆起電力のはね上がりが出ます。リレーの接点も、この押しボタンで代わりに描けます。ほかの解析 (DC動作点・AC など) は、離した状態のままです", |ui| {
                        let mut on = c.contact.is_some();
                        if ui.checkbox(&mut on, i18n::tr("過渡解析で接点を動かす")).on_hover_text(i18n::tr("チェックを付けると、過渡解析で下の時刻に接点が動きます。外すと、ずっと離したまま (開いたまま) です")).changed() {
                            c.contact = on.then(sch_core::contact::ContactMotion::default);
                        }
                        if let Some(m) = c.contact.as_mut() {
                            egui::Grid::new(("contact", i)).num_columns(2).spacing([8.0, 4.0]).show(ui, |ui| {
                                let ms = |ui: &mut egui::Ui, label: &str, v: &mut f64, tip: &str| {
                                    ui.label(i18n::tr_dyn(label));
                                    let mut x = *v * 1e3;
                                    if ui.add(egui::DragValue::new(&mut x).speed(0.05).range(0.0..=1e6).suffix(" ms")).on_hover_text(i18n::tr_dyn(tip)).changed() {
                                        *v = x * 1e-3;
                                    }
                                    ui.end_row();
                                };
                                ms(ui, closes, &mut m.at, "接点が動く時刻 (過渡解析の始まりから)");
                                ms(ui, opens, &mut m.release, "接点が元に戻る時刻。0 なら戻りません");
                                ui.label(i18n::tr("ばたつく回数"));
                                ui.add(egui::DragValue::new(&mut m.bounces).range(0..=20)).on_hover_text(i18n::tr("動いたあと、元の側に戻ってはまた動く回数。小さいスイッチやリレーで数回、0 ならばたつきません"));
                                ui.end_row();
                                ms(ui, "ばたつく時間", &mut m.span, "ばたつきが続く時間。多くの接点で 0.5〜5 ms。1 回ごとに短くなります");
                            });
                        }
                    });
                }
                // the board and model side of the part: more rows of the table above
                if !c.kind.is_power_symbol() && c.sub.is_none() {
                    crate::style::dom::scope_explained(ui, "group#board_model", "基板とモデル", "基板に載せる部品の形 (フットプリント) と、シミュレーションに使うモデル", |ui| {
                        egui::Grid::new(("part_board", i)).num_columns(2).min_col_width(label_width).spacing([8.0, 5.0]).show(ui, |ui| {
                            ui.label(i18n::tr("フットプリント"));
                            let tip = i18n::tr("基板に載せる部品の形 (パッドの並び)。実物の部品の寸法に合わせて選びます");
                            if c.custom.is_some() {
                                ui.add(egui::Label::new(&c.footprint).truncate()).on_hover_text(i18n::trf!("{}\nライブラリの部品の形は、部品と一緒に決まっています。変えるときは、部品作成フォームの「部品の形」で直します", c.footprint));
                            } else {
                                let current = c.footprint_name();
                                egui::ComboBox::from_id_salt(("footprint", i)).width(ui.available_width()).truncate().selected_text(current).show_ui(ui, |ui| {
                                    for n in pcb_core::footprints::names() {
                                        ui.selectable_value(&mut c.footprint, n.clone(), n);
                                    }
                                }).response.on_hover_text(tip);
                            }
                            ui.end_row();
                            if let Some(sym) = &c.custom {
                                ui.label(i18n::tr("モデル"));
                                match &sym.sim {
                                    Some(m) => {
                                        // the same model as the library part (same name, same text): its notes are the current ones,
                                        // also for a circuit saved before the notes existed or before they were reworded
                                        // (the sample refresh, tests/sample_models.rs, replaces only the model text)
                                        let from_library = self.library.iter().find(|d| d.name == sym.name && d.sim.as_ref().is_some_and(|x| x.text == m.text)).and_then(|d| d.sim.as_ref()).map(|x| &x.limits).filter(|l| !l.is_empty());
                                        ui.add(egui::Label::new(&m.name).truncate()).on_hover_text(&m.name);
                                        ui.end_row();
                                        // a row of its own, so that "モデル" stays beside the name
                                        ui.label("");
                                        ui.vertical(|ui| super::model_notes_ui(ui, &sym.name, m, from_library.map_or(&m.limits[..], |l| l.as_slice()), "placed_origin"));
                                    }
                                    None => {
                                        ui.colored_label(crate::theme::warn(), i18n::tr("シミュレーションモデルなし"));
                                    }
                                }
                                ui.end_row();
                            }
                        });
                        ui.checkbox(&mut c.sim_only, i18n::tr("シミュレーション専用 (基板に載せない)"))
                            .on_hover_text(i18n::tr("試験用の電源や、測る相手の代わりに置いた抵抗など、実物の基板には要らない部品に付けます。付けると、基板の取り込み・部品表・購入リストに出ません (シミュレーションには使われます)"));
                        ui.checkbox(&mut c.dnp, i18n::tr("実装しない (パッドだけ残す)"))
                            .on_hover_text(i18n::tr("基板にパッドは残しますが、部品は付けません (DNP)。あとで付けるかもしれない部品や、付けるか付けないかで設定を変える抵抗などに使います。部品表・購入リスト・配置データ・はんだペーストから外れ、シミュレーションでも付いていないものとして計算します。回路図では × が付きます"));
                        // (the way on a board built by hand is chosen in the prototype tab, beside the part's holes: mount_choice_ui)
                    });
                }
                // the parts its data sheet recommends beside it (a regulator's capacitors)
                if let Some(n) = c.custom.as_ref().map(|s| s.companions.len()).filter(|n| *n > 0) {
                    let names: Vec<String> = c.custom.as_ref().map(|s| s.companions.iter().map(|x| format!("{} {}", x.name, x.value)).collect()).unwrap_or_default();
                    if ui
                        .button(i18n::trf!("推奨の周辺部品を置く ({n})"))
                        .on_hover_text(i18n::trf!("データシートがこの部品のそばに付けるように言う部品 ({}) を、ピンのそばに置いて線をつなぎます (GND の側は GND の記号)。置いたあと、位置は動かせます。元に戻すは Ctrl+Z", names.join("、")))
                        .clicked()
                    {
                        place_companions = Some(i);
                    }
                }
                if let Some(sub) = c.sub.as_mut() {
                    if ui.button(i18n::tr("シートの中を開く")).on_hover_text(i18n::tr("この記号が表すシートを開きます (記号のダブルクリックでも開きます)。直すと、同じシートを使う全部の記号に効きます")).clicked() {
                        open_sheet = Some(sub.sheet);
                    }
                    if !sub_rows.is_empty() {
                        part_group(ui, "sub_values", &i18n::trf!("このコピーだけの値 ({})", sub.values.len()), "書いた部品だけ別の値 (空欄 = シートのまま)。同じシートを何回も使うとき、チャンネルごとに抵抗値などを変えたい部品だけ、ここに書きます。シートの中の部品は、そのままです。コピーの部品は R1_CH1 のように別の番号になり、シミュレーションにも基板にも、ここの値が使われます", |ui| {
                            {
                                egui::Grid::new(("sub_values_grid", i)).num_columns(3).spacing([8.0, 4.0]).show(ui, |ui| {
                                    for (refdes, base) in &sub_rows {
                                        let mut text = sub.values.get(refdes).cloned().unwrap_or_default();
                                        ui.label(refdes);
                                        ui.small(base).on_hover_text(i18n::tr("シートの値"));
                                        if ui.add(egui::TextEdit::singleline(&mut text).hint_text(base.as_str()).desired_width(f32::INFINITY)).on_hover_text(i18n::tr("このコピーでの値。空欄にすると、シートの値に戻ります")).changed() {
                                            if text.trim().is_empty() {
                                                sub.values.remove(refdes);
                                            } else {
                                                sub.values.insert(refdes.clone(), text);
                                            }
                                        }
                                        ui.end_row();
                                    }
                                });
                            }
                        });
                    }
                } else {
                    advice_ui(ui, &*c, self.dc.as_ref(), fresh, &self.library);
                }
                ui.add_space(crate::theme::SPACE_S);
                // the pins this part does not use: marked, ERC stops asking about them
                if !c.kind.is_power_symbol() && c.sub.is_none() {
                    let pins: Vec<(String, String)> = match &c.custom {
                        Some(s) => s.pins.iter().map(|p| (p.number.clone(), p.name.clone())).collect(),
                        None => c.kind.pins().into_iter().map(|(n, _)| (n.clone(), n)).collect(),
                    };
                    let marked = self.sch.no_connects.iter().filter(|(r, _)| *r == c.refdes).count();
                    let title = if marked > 0 { i18n::trf!("使わないピン (NC) ({marked})") } else { i18n::tr("使わないピン (NC)").to_string() };
                    // a part of two pins has none to spare; the marks it already has stay in reach
                    if pins.len() >= 3 || marked > 0 {
                        part_group(ui, "nc", &title, "つながないピンに印を付けます。回路図に × が出て、ERC は「未接続」と言わなくなります。データシートが「開放のまま」と言うピンや、使わない出力などに付けます。つなぎ忘れとの区別が付くので、本当のミスだけが ERC に残ります。あとから線やラベルでつなぐと、ERC が印との食い違いを知らせます", |ui| {
                            // the pins side by side, and a scroll for a part with many: the band stays short
                            egui::ScrollArea::vertical().id_salt(("nc_pins", i)).max_height(110.0).show(ui, |ui| ui.horizontal_wrapped(|ui| {
                                for (num, name) in &pins {
                                    let mut on = self.sch.no_connects.iter().any(|(r, p)| *r == c.refdes && p == num);
                                    let text = if name.is_empty() || name == num { num.clone() } else { format!("{num}  {name}") };
                                    if ui.checkbox(&mut on, text).on_hover_text(i18n::tr("チェックを付けると、このピンは使わない (つながない) ピンになります")).changed() {
                                        if on {
                                            self.sch.no_connects.push((c.refdes.clone(), num.clone()));
                                        } else {
                                            self.sch.no_connects.retain(|(r, p)| !(*r == c.refdes && p == num));
                                        }
                                    }
                                }
                            }));
                        });
                    }
                }
                // where to buy this very part: reaches the shopping list and the BOM of the board
                if !c.kind.is_power_symbol() && c.sub.is_none() && !c.sim_only && c.kind != Kind::Ground {
                    part_group(ui, "shops", "買う部品の型番", "メーカーの型番と、店の型番です。店のページで確かめた型番だけ入れます。購入リストと部品表に出ます (空欄なら、検索リンクになります)。抵抗やコンデンサのように、ライブラリ部品ではない部品に、買う型番を付けられます。ライブラリ部品が型番を持っているときは、ここに書いた型番が優先されます。間違った型番より、空欄のほうがよいです", |ui| {
                        egui::Grid::new(("shops", i)).num_columns(2).spacing([8.0, 4.0]).show(ui, |ui| {
                            for (v, label, hint, tip) in [
                                (&mut c.maker, "メーカー", "例: YAGEO", "部品を作っている会社の名前。部品表に出ます"),
                                (&mut c.mpn, "メーカー型番", "例: RC0805FR-0710KL", "メーカーが付けた、注文に使う型番 (MPN)。部品表に出て、購入リストの検索リンクもこの型番で探します。データシートか店のページで確かめたものだけ入れます"),
                            ] {
                                ui.label(i18n::tr_dyn(label));
                                ui.add(egui::TextEdit::singleline(v).hint_text(i18n::tr_dyn(hint)).desired_width(f32::INFINITY)).on_hover_text(i18n::tr_dyn(tip));
                                ui.end_row();
                            }
                            for (id, label, hint) in [("akizuki", "秋月", "秋月電子通商の商品コード (例: 100941)"), ("digikey", "DigiKey", "DigiKey で検索できる型番 (例: RC0805FR-071KL)"), ("lcsc", "LCSC", "LCSC の部品番号 (C + 数字。例: C25804)")] {
                                let mut v = c.shops.get(id).cloned().unwrap_or_default();
                                ui.label(label);
                                ui.add(egui::TextEdit::singleline(&mut v).hint_text(i18n::tr("空欄 = 検索リンク")).desired_width(f32::INFINITY)).on_hover_text(hint);
                                ui.end_row();
                                if v.is_empty() {
                                    c.shops.remove(id);
                                } else {
                                    c.shops.insert(id.to_string(), v);
                                }
                            }
                        });
                    });
                    part_group(ui, "fields", "自由な欄", "部品表に、好きな名前の列を足します (棚番号・許容差・代わりの部品・備考など)。1 つの部品に足した欄は、ほかの部品にも出ます。書いた部品が 1 つでもあれば、基板の部品表・購入リスト・設計の報告書に、その名前の列が出ます。シミュレーションには使いません", |ui| {
                        drop_field = own_fields(ui, i, c, &field_names);
                    });
                }
            }
        if let Some(name) = drop_field {
            self.sch.remove_field(&name);
            self.status = i18n::trf!("欄「{name}」を、全部の部品から消しました (Ctrl+Z で戻せます)");
        }
        if let Some(Sel::Comp(i)) = self.selected
            && i < self.sch.components.len()
        {
            self.adc_read_ui(ui, i);
        }
        if let Some(k) = open_sheet {
            let via = match self.selected {
                Some(Sel::Comp(i)) => self.sch.components.get(i).map(|c| c.refdes.clone()),
                _ => None,
            };
            self.enter_sheet(k, via.as_deref());
        }
        // an edit of a unit's number, value or footprint: the same in the part's other units
        if let Some((i, refdes, value, footprint, build)) = before
            && let Some(c) = self.sch.components.get(i)
            && (c.refdes != refdes || c.value != value || c.footprint != footprint || (c.dnp, c.maker.clone(), c.mpn.clone(), c.fields.clone()) != build)
        {
            self.sch.sync_units(i, &refdes);
        }
        if let Some(i) = next_unit {
            match self.sch.place_next_unit(i) {
                Some(k) => {
                    self.status = i18n::trf!("{} を置きました", self.sch.components[k].shown_refdes());
                    self.selected = Some(Sel::Comp(k));
                }
                None => self.status = i18n::tr("この部品のユニットは全部置いてあります").to_string(),
            }
        }
        if let Some(k) = place_companions {
            self.status = match self.sch.place_companions(k) {
                Ok(placed) => i18n::trf!("推奨の周辺部品を置きました: {}", placed.join("・")),
                Err(e) => e,
            };
        }
    }

    /// One row of actions on the selection: rotate, the clipboard, delete.
    fn selection_actions(&mut self, ui: &mut egui::Ui) {
        if self.has_selection() || !self.clipboard.is_empty() {
            let has = self.has_selection();
            // one joined bar of small picture buttons: change the part, then the clipboard (the keys do the same; the names are in the hover)
            let rotatable = matches!(self.selected, Some(Sel::Comp(_)));
            let has_clip = !self.clipboard.is_empty();
            use crate::icons::Icon;
            let items: [(Icon, &str, bool, &str); 6] = [
                (Icon::Rotate, "回転 (R)", rotatable, "部品を 90° 回します (R キーでも同じです)"),
                (Icon::Duplicate, "複製", has, "コピーしてすぐ貼り付けます (Ctrl+D)"),
                (Icon::Trash, "削除 (Delete)", has, "選んだものを消します (Delete キーでも同じです)"),
                (Icon::Copy, "コピー", has, "選んだ部品・線・ラベルをコピーします (Ctrl+C)。部品のピンについているネットラベルも一緒にコピーされます"),
                (Icon::Cut, "切り取り", has, "コピーして、元のものを消します (Ctrl+X)"),
                (Icon::Paste, "貼り付け", has_clip, "コピーしたものを、近くの空いた所に置きます (Ctrl+V)。部品番号は新しくなります。貼ったあと、ドラッグで動かせます"),
            ];
            let mut pressed = None;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                let width = ui.available_width() / items.len() as f32;
                for (n, (icon, name, enabled, tip)) in items.iter().enumerate() {
                    let first = if n == 0 { 4 } else { 0 };
                    let last = if n + 1 == items.len() { 4 } else { 0 };
                    let corners = egui::CornerRadius { nw: first, sw: first, ne: last, se: last };
                    let tip = format!("{}\n{}", i18n::tr_dyn(name), i18n::tr_dyn(tip));
                    let r = crate::icons::segment_button(ui, *icon, "", "", false, *enabled, &tip, width, corners);
                    if self.lit(r, name).clicked() {
                        pressed = Some(n);
                    }
                }
            });
            match pressed {
                Some(0) => {
                    if let Some(Sel::Comp(i)) = self.selected {
                        self.rotate_req = Some(i);
                    }
                }
                Some(1) => {
                    self.duplicate_selection();
                }
                Some(2) => {
                    self.delete_selected();
                }
                Some(3) => {
                    self.copy_selection();
                }
                Some(4) => {
                    self.cut_selection();
                }
                Some(5) => {
                    self.paste_clipboard();
                }
                _ => {}
            }
        }
    }

    /// Opens the settings window of the selected part at `pos` (the right click on it, or `--part-window`).
    pub(crate) fn open_part_window(&mut self, pos: egui::Pos2) {
        if let Some(Sel::Comp(i)) = self.selected {
            self.popup_serial += 1;
            self.part_popup = Some((i, pos, self.popup_serial));
        }
    }

    /// The settings window opened by right-clicking a part: the same editor as the left panel's
    /// "選択中の部品" section, next to the part. Closes when another thing gets selected.
    pub fn part_popup_window(&mut self, ctx: &egui::Context) {
        if let Some(d) = self.desk.as_mut() {
            d.part_popup_window(ctx);
            return;
        }
        let Some((i, pos, serial)) = self.part_popup else { return };
        if self.selected != Some(Sel::Comp(i)) || i >= self.sch.components.len() {
            self.part_popup = None;
            return;
        }
        let c = &self.sch.components[i];
        let title = if c.kind.is_power_symbol() { i18n::tr("部品の設定").to_string() } else { i18n::trf!("部品の設定: {}", c.refdes) };
        let mut open = true;
        egui::Window::new(title)
            .id(egui::Id::new(("part_popup", serial)))
            .open(&mut open)
            .default_pos(pos + egui::vec2(12.0, 12.0))
            .default_width(330.0)
            .show(ctx, |ui| crate::widgets::window_body(ui, |ui| {
                crate::style::dom::scope(ui, "band#props_window", |ui| self.panel_properties(ui));
            }));
        if !open || ctx.input(|i| i.key_pressed(egui::Key::Escape)) || self.selected != Some(Sel::Comp(i)) {
            self.part_popup = None;
        }
    }
}

/// The width of `text` on a button or a label.
fn text_width(ui: &egui::Ui, text: &str) -> f32 {
    ui.painter().layout_no_wrap(text.to_string(), egui::TextStyle::Body.resolve(ui.style()), egui::Color32::WHITE).size().x
}

/// What can be typed in the value field of a part of this kind (shown when the pointer rests on the field).
fn value_hint(kind: Kind) -> &'static str {
    match kind {
        Kind::Capacitor => "容量。例: 100n / 4.7u
100n ESR=20m ESL=5n … 等価直列抵抗・インダクタンスも入れられます
100u IC=3.2 … 過渡解析を始めるときの電圧 (電池の代わりに使えます)
22u BIAS=60 … 直流の電圧がかかると、セラミックコンデンサの容量は下がります。その下がる割合 (%) です (例: 16V 品の 22u は、5V で約 60% 下がります)",
        Kind::Inductor => "インダクタンス。例: 10u / 1m
10u DCR=0.1 … 巻線抵抗も入れられます",
        Kind::Resistor => "抵抗値。例: 100 / 4.7k / 1Meg (k = 1000、Meg = 100万、m = 1/1000、u = 1/100万、n、p)",
        Kind::Pot => "ボリュームの全体の抵抗値と、つまみの位置。例:
10k … 10kΩ、つまみは真ん中
10k POS=30 … つまみを 30 % の位置に (0 % で 2 番の足が 1 番の側、100 % で 3 番の側)",
        Kind::VSource => "電源の値。例:
5 … 直流 5V
SIN(0 1 1k) … 正弦波 (中心 振幅 周波数)
PULSE(0 5 100u 1u 1u 400u 1m) … 方形波 (低 高 遅延 立上り 立下り 幅 周期)
PWL(0 0 1m 5) … 折れ線 (時間 電圧 の組)
5 AC 1 … AC解析の入力にする
NOISE(0.05 1Meg) … ノイズ (実効値 最高周波数)。5 + NOISE(0.05 1Meg) + SIN(0 0.02 100k) のように + でつなげます (+ の前後は空白)",
        Kind::ISource => "電流源の値 (正の値で + のピンから回路へ流れ出します)。例:
10m … 直流 10mA
PULSE(10m 100m 1m 1u 1u 2m 4m) … 負荷の急変 (10mA と 100mA を 2ms ずつ)
SIN(1m 0.5m 1k) … 交流 (中心 振幅 周波数)
0 AC 1 … AC解析の入力にする (インピーダンスを測るなど)",
        _ => "部品の値。単位つきの数字は 10k, 100n, 4.7u のように書けます",
    }
}

/// Common wattages of resistors, smallest first.
const RESISTOR_WATTS: &[f64] = &[0.0625, 0.1, 0.125, 0.25, 0.5, 1.0, 2.0, 5.0];

fn watt_label(w: f64) -> String {
    match w {
        w if (w - 0.0625).abs() < 1e-9 => "1/16W".into(),
        w if (w - 0.125).abs() < 1e-9 => "1/8W".into(),
        w if (w - 0.25).abs() < 1e-9 => "1/4W".into(),
        w if (w - 0.5).abs() < 1e-9 => "1/2W".into(),
        w => format!("{}W", sch_core_trim(w)),
    }
}

fn sch_core_trim(v: f64) -> String {
    let s = format!("{v:.3}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// "部品選びのヒント" for the selected part: its data sheet figures, what this circuit asks of it (from the
/// DC result), the rating it would need with a margin of 2, whether it has that, and library parts that do.
fn advice_ui(ui: &mut egui::Ui, c: &Component, dc: Option<&DcView>, fresh: bool, library: &[PartDef]) {
    let lib_def = c.custom.as_ref().and_then(|s| library.iter().find(|d| d.name == s.name));
    let ratings = c.custom.as_ref().and_then(|s| s.ratings.as_ref()).or_else(|| lib_def.and_then(|d| d.ratings.as_ref()));
    if c.kind != Kind::Resistor && c.custom.is_none() {
        return;
    }
    // a heading with the whole advice in its hover and the verdict on one line under it (not a fold inside the part's band)
    let body = |ui: &mut egui::Ui| {
        ui.set_max_width(380.0);
        if let Some(r) = ratings.filter(|r| !r.is_empty()) {
            crate::widgets::section_heading(ui, "データシートの情報");
            for l in r.summary().lines() {
                ui.label(i18n::tr_text(&format!("・{l}")));
            }
        } else if c.custom.is_some() {
            ui.label(i18n::tr("この部品には、定格 (データシートの情報) が入っていません。「＋ 部品を作る」の部品フォームの「データシートの情報」で入れられます"));
        }
        let Some(view) = dc else {
            ui.label(i18n::tr("DC動作点を解析すると、この回路でこの部品にかかる電流・電力と、必要な定格が出ます"));
            return;
        };
        let Ok(res) = &view.outcome else {
            ui.label(i18n::tr("DC動作点が解けていないので、必要な定格を出せません"));
            return;
        };
        if !fresh {
            ui.colored_label(crate::theme::warn(), i18n::tr("回路を変えたので、いまは前の解析結果です。DC動作点をもう一度解析してください"));
        }
        let st = sim_core::stress(res, &c.refdes);
        let (Some(i), Some(p)) = (st.i, st.p) else {
            ui.label(i18n::tr("この部品は、解析結果に個別の値がありません (IC の内部モデルなど)"));
            return;
        };
        ui.separator();
        crate::widgets::section_heading(ui, "この回路でかかる値");
        ui.label(i18n::trf!("・電流 {}  電力 {}", eng(i, "A"), eng(p, "W")));
        if matches!(c.custom.as_ref().and_then(|s| s.sim.as_ref()).map(|m| m.element.to_ascii_uppercase()).as_deref(), Some("Q" | "M" | "J")) {
            ui.label(i18n::trf!("・部品の両端の電圧 (Vce / Vds) {}", eng(st.v.unwrap_or(0.0), "V")));
        }
        ui.label(i18n::trf!("・回路の最大電圧 {}", eng(st.v_circuit, "V")));
        let req = sim_core::requirement(&st, 2.0);
        crate::widgets::section_heading(ui, "余裕を 2 倍とるなら").on_hover_text(i18n::tr("部品は、定格ぎりぎりで使うと、熱や劣化で壊れやすくなります。電圧・電流・電力は、最低でも 2 倍の余裕を見るのが、初学者の目安です"));
        if c.kind == Kind::Resistor {
            let need = req.p_min;
            let pick = RESISTOR_WATTS.iter().copied().find(|w| *w >= need);
            ui.label(i18n::trf!("・抵抗の定格電力 {} 以上 → {}", eng(need, "W"), pick.map_or("5W を超えます。電流を減らすか、抵抗を直列・並列に分けてください".to_string(), |w| format!("{} の抵抗が使えます", watt_label(w)))));
            return;
        }
        ui.label(i18n::trf!("・最大電圧 {} 以上 / 最大電流 {} 以上 / 最大電力 {} 以上", eng(req.v_min, "V"), eng(req.i_min, "A"), eng(req.p_min, "W")));
        match ratings.filter(|r| !r.is_empty()) {
            Some(r) => {
                let ok = sim_core::meets(&req, r, true);
                let (text, color) = if ok { ("✔ この部品は、2 倍の余裕を満たしています", crate::theme::ok()) } else { ("✖ この部品は、2 倍の余裕を満たしていません (いずれかの最大定格が足りない、または不明です)", crate::theme::error()) };
                ui.colored_label(color, i18n::tr(text));
            }
            None => {
                ui.label(i18n::tr("この部品の定格が分からないので、判定できません。データシートで、上の条件を満たすか確かめてください"));
            }
        }
        // library parts of the same kind that would do
        if let Some(def) = lib_def {
            let cat = if def.category.is_empty() { None } else { Some(def.category.as_str()) };
            let mut ok: Vec<&PartDef> = library.iter().filter(|d| d.name != def.name && cat.is_some_and(|c| d.category == c) && d.ratings.as_ref().is_some_and(|r| sim_core::meets(&req, r, true))).collect();
            ok.sort_by(|a, b| a.name.cmp(&b.name));
            if !ok.is_empty() {
                crate::widgets::section_heading(ui, "同じ種類で、条件を満たすライブラリ部品");
                ui.horizontal_wrapped(|ui| {
                    for d in ok.iter().take(8) {
                        ui.label(&d.name).on_hover_text(d.ratings.as_ref().map(|r| r.summary()).unwrap_or_default());
                    }
                });
            }
        }
    };
    ui.add_space(crate::theme::SPACE_S);
    ui.horizontal(|ui| {
        crate::widgets::heading_inline(ui, "部品選びのヒント");
        ui.add(egui::Label::new(egui::RichText::new("(?)").weak()).sense(egui::Sense::hover())).on_hover_cursor(egui::CursorIcon::Help).on_hover_ui(body);
    });
    let (text, color) = advice_verdict(c, ratings, dc, fresh);
    if !text.is_empty() {
        ui.small(egui::RichText::new(text).color(color.unwrap_or(ui.visuals().weak_text_color())));
    }
}

/// The one line under "部品選びのヒント": whether the part has twice the voltage, current and power this circuit puts on it.
fn advice_verdict(c: &Component, ratings: Option<&sch_core::PartRatings>, dc: Option<&DcView>, fresh: bool) -> (String, Option<egui::Color32>) {
    let Some(Ok(res)) = dc.map(|v| &v.outcome) else {
        return (i18n::tr("DC動作点を解析すると、必要な定格が出ます").to_string(), None);
    };
    let st = sim_core::stress(res, &c.refdes);
    if st.i.is_none() || st.p.is_none() {
        // nothing of its own in the result (an IC's insides): the hover says so, no line here
        return (String::new(), None);
    }
    let req = sim_core::requirement(&st, 2.0);
    let stale = if fresh { String::new() } else { i18n::tr(" (前の解析の結果)").to_string() };
    if c.kind == Kind::Resistor {
        return match RESISTOR_WATTS.iter().copied().find(|w| *w >= req.p_min) {
            Some(w) => (i18n::trf!("{} の抵抗が使えます (2 倍の余裕){stale}", watt_label(w)), None),
            None => (i18n::trf!("5W を超えます。電流を減らすか、抵抗を分けてください{stale}"), Some(crate::theme::error())),
        };
    }
    match ratings.filter(|r| !r.is_empty()) {
        Some(r) if sim_core::meets(&req, r, true) => (i18n::trf!("✔ 2 倍の余裕を満たしています{stale}"), Some(crate::theme::ok())),
        Some(_) => (i18n::trf!("✖ 2 倍の余裕を満たしていません{stale}"), Some(crate::theme::error())),
        None => (i18n::trf!("定格が分からないので判定できません{stale}"), None),
    }
}

/// A heading inside the selected part's band, with its explanation behind "(?)": the band folds already, so its topics are
/// headings, not folds (at most two levels, ui-rules.md).
/// The boxes of the own fields (`Component::fields`) of part `i`: one for every name used in the schematic, and a row that adds a name.
/// Returns the name to take off every part.
fn own_fields(ui: &mut egui::Ui, i: usize, c: &mut sch_core::Component, names: &std::collections::BTreeSet<String>) -> Option<String> {
    let mut gone = None;
    egui::Grid::new(("own_fields", i)).num_columns(2).spacing([8.0, 4.0]).show(ui, |ui| {
        for name in names {
            ui.label(name);
            ui.horizontal(|ui| {
                let mut v = c.fields.get(name).cloned().unwrap_or_default();
                let wide = (ui.available_width() - 30.0).max(60.0);
                if ui.add(egui::TextEdit::singleline(&mut v).desired_width(wide)).on_hover_text(i18n::tr("この部品の、この列に書く文字。空なら、部品表のこの部品の行は空欄になります")).changed() {
                    c.fields.insert(name.clone(), v);
                }
                if ui.small_button("×").on_hover_text(i18n::tr("この欄を、全部の部品から消します (ほかの部品に書いた文字も消えます。Ctrl+Z で戻せます)")).clicked() {
                    gone = Some(name.clone());
                }
            });
            ui.end_row();
        }
    });
    let id = ui.id().with("new_field");
    let mut new: String = ui.data_mut(|d| d.get_temp(id)).unwrap_or_default();
    ui.horizontal(|ui| {
        let resp = ui.add(egui::TextEdit::singleline(&mut new).hint_text(i18n::tr("例: 棚番号")).desired_width(120.0)).on_hover_text(i18n::tr("足す欄の名前。部品表の列の見出しになります"));
        let enter = resp.lost_focus() && ui.input(|k| k.key_pressed(egui::Key::Enter));
        if (ui.button(i18n::tr("欄を足す")).on_hover_text(i18n::tr("この名前の欄を足します。ほかの部品の設定にも、同じ欄が出ます")).clicked() || enter)
            && let Ok(name) = sch_core::check_field_name(&new)
        {
            c.fields.entry(name).or_default();
            new.clear();
        }
    });
    if !new.trim().is_empty()
        && let Err(e) = sch_core::check_field_name(&new)
    {
        ui.colored_label(crate::theme::error(), i18n::tr_dyn(&e));
    }
    ui.data_mut(|d| d.insert_temp(id, new));
    gone
}

/// A headed group of the picked part's settings, marked `group#name` for the style sheet. Folded by the sheet (`collapsible`), the
/// band carries the title and the heading is left out.
#[track_caller]
fn part_group<R>(ui: &mut egui::Ui, name: &str, title: &str, tip: &str, body: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let what = format!("group#{name}");
    // folded by the sheet: the band says the title and its hover the tip, so not again inside
    let folded = crate::style::dom::folds(ui, &what);
    crate::style::dom::scope_explained(ui, &what, title, tip, |ui| {
        if !folded {
            ui.add_space(crate::theme::SPACE_S);
            ui.horizontal(|ui| {
                crate::widgets::heading_inline(ui, title);
                crate::icons::help(ui, tip);
            });
        }
        body(ui)
    })
}
