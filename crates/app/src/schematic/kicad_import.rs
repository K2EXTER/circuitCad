//! "KiCadから取り込み" window: pick parts from a `.kicad_sym` (or legacy `.lib`) file and a `.kicad_mod` footprint, or from a maker's zip
//! (Ultra Librarian, SnapEDA ... with KiCad chosen) that holds both and perhaps a STEP model, and add them to the library. The same
//! window takes what the user saved from EasyEDA (`part_lib::easyeda`).

use super::*;
use part_lib::easyeda;
use part_lib::kicad::{self, KicadFootprint, KicadSymbol};

pub(super) struct KicadImport {
    file: String,
    /// The file is EasyEDA's (its footprint is a file of its own, as `.kicad_mod` is KiCad's).
    easyeda: bool,
    syms: Vec<KicadSymbol>,
    fp: Option<KicadFootprint>,
    fp_file: String,
    /// The footprints of a zip, and the STEP model (name, bytes) it holds, if any.
    zip_fps: Vec<KicadFootprint>,
    step: Option<(String, Vec<u8>)>,
    /// Whether the zip is what was read (it should have had a STEP).
    from_zip: bool,
    /// A `.kicad_mod` read alone: the pins are named by their numbers until the part form names them.
    alone: bool,
    use_step: bool,
    filter: String,
    sel: Option<usize>,
    /// The symbol to draw with (empty = decided from the name and pins).
    glyph: String,
    /// Parts added from this window, and what the last add did.
    added: Vec<String>,
    done: Option<String>,
    msg: String,
}

impl KicadImport {
    /// Selects a symbol; the footprint of the zip that goes with it is taken along.
    fn select(&mut self, i: usize) {
        self.sel = Some(i);
        self.msg.clear();
        self.done = None;
        if let Some(f) = self.syms.get(i).and_then(|s| kicad::pick_footprint(s, &self.zip_fps)) {
            self.fp_file = self.zip_fps[f].name.clone();
            self.fp = Some(self.zip_fps[f].clone());
        }
    }
}

/// The room of the list of parts, at the left of the window.
const LIST_W: f32 = 230.0;
const LIST_H: f32 = 460.0;

/// What is in the window.
impl KicadImport {
    /// The parts of the file, narrowed by the search box.
    fn list_ui(&mut self, ui: &mut egui::Ui) {
        ui.add(egui::TextEdit::singleline(&mut self.filter).desired_width(f32::INFINITY).hint_text(i18n::tr("検索 (例: LM358、OPAMP)"))).on_hover_text(i18n::tr("名前・説明に含まれる文字で絞り込みます"));
        let f = self.filter.to_lowercase();
        let mut clicked = None;
        let mut shown = 0;
        egui::ScrollArea::vertical().max_height(LIST_H - 30.0).min_scrolled_height(LIST_H - 30.0).auto_shrink([false, true]).id_salt("kicad_list").show(ui, |ui| {
            for (i, s) in self.syms.iter().enumerate() {
                if !f.is_empty() && !s.name.to_lowercase().contains(&f) && !s.description.to_lowercase().contains(&f) {
                    continue;
                }
                shown += 1;
                let label = i18n::trf!("{}{} ({}ピン)", if self.added.contains(&s.name) { "✔ " } else { "" }, s.name, s.pins.len());
                if ui.selectable_label(self.sel == Some(i), label).on_hover_text(&s.description).clicked() {
                    clicked = Some(i);
                }
            }
        });
        if shown == 0 {
            ui.weak(i18n::tr("合う部品がありません"));
        }
        if let Some(i) = clicked {
            self.select(i);
        }
    }

    /// The chosen part: what it is, how it will look, what goes with it, and the button that adds it (true: pressed).
    fn part_ui(&mut self, ui: &mut egui::Ui) -> bool {
        let Some(s) = self.sel.and_then(|i| self.syms.get(i)).cloned() else {
            // the list reads as plain text: say that a part is to be picked from it
            ui.colored_label(crate::theme::info(), i18n::tr("← 取り込む部品を、一覧から1つ選んでください"));
            self.messages_ui(ui);
            return false;
        };
        ui.horizontal_wrapped(|ui| {
            crate::widgets::heading_inline(ui, &s.name);
            ui.weak(i18n::trf!("{} ピン", s.pins.len()));
            ui.label(&s.description);
        });
        if self.alone {
            crate::icons::help_label(
                ui,
                "フットプリントだけから作ります。ピンの名前は番号のままです",
                "追加したあと、ライブラリ部品の「編集…」でピンに名前を付けてください。同じ名前にしたピン (USB-C の 4 つの GND など) は、ピンの表の「同じ名前をまとめる」で 1 本にできます。",
            );
        }
        // how it will look: the symbol (KiCad's drawing when the pins line up, else the box or the chosen symbol) and the pads
        let shape = make_symbol(self, &s);
        let mut why_not = None;
        ui.columns(2, |c| {
            crate::widgets::section_heading(&mut c[0], "回路図の記号");
            crate::widgets::section_heading(&mut c[1], if self.fp.is_some() { "パッド" } else { "パッド (仮)" });
            match &shape {
                Ok(def) => {
                    crate::part_form::symbol_preview(&mut c[0], def);
                    if let Ok(fp) = def.footprint() {
                        crate::part_form::footprint_preview(&mut c[1], &fp);
                    }
                    let boxed = s.drawing.as_ref().is_some_and(|d| !d.raw.is_empty()) && self.glyph.is_empty();
                    let (text, long) = if self.easyeda && def.symbol_art.is_some() {
                        ("EasyEDA の絵のまま", "ピンの位置も EasyEDA と同じです。あとで部品の「編集…」の「③ ピン」で絵を直せます")
                    } else if self.easyeda && boxed {
                        ("EasyEDA の絵は合わせられないので、箱で描きます", "このソフトのピンは箱の辺に 2 目盛り (2.54 mm) おきに並びます。記号のピンが 2.54 mm の格子から外れている・同じ辺で出っ張りが違う・ユニットが複数ある、などのときは合わせられません")
                    } else if def.symbol_art.is_some() {
                        ("KiCad の絵のまま", "ピンの位置も KiCad と同じです。あとで部品の「編集…」の「③ ピン」で絵を直せます")
                    } else if boxed {
                        ("KiCad の絵は合わせられないので、箱で描きます", "このソフトのピンは箱の辺に 2 目盛り (2.54 mm) おきに並びます。KiCad の記号のピンが 2.54 mm の格子から外れている・同じ辺で出っ張りが違う・ユニットが複数ある、などのときは合わせられません")
                    } else {
                        ("", "")
                    };
                    if !text.is_empty() {
                        crate::icons::help_small(&mut c[0], text, long);
                    }
                }
                Err(e) => {
                    c[0].colored_label(crate::theme::error(), i18n::tr_dyn(e));
                    why_not = Some("この組み合わせでは部品を作れません。上の赤い行を見てください");
                }
            }
        });
        ui.add_space(4.0);
        egui::Grid::new("kicad_with").num_columns(2).show(ui, |ui| {
            ui.label(i18n::tr("記号の形"));
            let sym = kicad::to_part(&s, None).ok().map(|d| d.symbol());
            crate::part_form::glyph_combo(ui, "kicad_glyph", &mut self.glyph, sym.as_ref());
            ui.end_row();
            ui.label(i18n::tr("フットプリント"));
            ui.vertical(|ui| self.footprint_ui(ui, &s));
            ui.end_row();
            if let Some((name, _)) = &self.step {
                ui.label(i18n::tr("3D の形"));
                ui.checkbox(&mut self.use_step, name).on_hover_text(i18n::tr("zip に入っていた STEP ファイルを、この部品の3Dの形にします (基板の「3Dで見る」に出ます)。パッドの上に、基板の面に立てて置きます。大きなファイルは三角形を間引いて保存します"));
                ui.end_row();
            } else if self.from_zip {
                ui.label(i18n::tr("3D の形"));
                crate::icons::help_label(ui, "この zip には入っていません", "ダウンロードのとき STEP も選ぶと、3D の形まで取り込めます。Ultra Librarian や SnapEDA は、ダウンロードの画面で 3D モデルにチェックを入れたときだけ STEP を zip に入れます");
                ui.end_row();
            }
        });
        ui.add_space(4.0);
        let add = crate::widgets::primary_button(ui, why_not, "ライブラリに追加").on_hover_text(i18n::tr("選んだ部品を、ライブラリに保存します")).clicked();
        self.messages_ui(ui);
        add
    }

    /// The footprint that goes with the part: the one in use, a file to read, and the others of the zip.
    fn footprint_ui(&mut self, ui: &mut egui::Ui, s: &KicadSymbol) {
        ui.horizontal(|ui| {
            if self.zip_fps.len() > 1 {
                let mut pick = None;
                egui::ComboBox::from_id_salt("kicad_zip_fp").selected_text(if self.fp.is_some() { self.fp_file.as_str() } else { i18n::tr("選んでください") }).show_ui(ui, |ui| {
                    for (i, f) in self.zip_fps.iter().enumerate() {
                        if ui.selectable_label(self.fp.as_ref().is_some_and(|c| c.name == f.name), &f.name).clicked() {
                            pick = Some(i);
                        }
                    }
                }).response.on_hover_text(i18n::tr("zip に複数のフットプリントが入っています。この部品に合うものを選びます"));
                if let Some(i) = pick {
                    self.fp_file = self.zip_fps[i].name.clone();
                    self.fp = Some(self.zip_fps[i].clone());
                }
            } else if self.fp.is_some() {
                ui.label(&self.fp_file);
            } else {
                ui.colored_label(crate::theme::warn(), i18n::tr("未選択")).on_hover_text(i18n::tr("仮のパッド (2.54mm の1列) になります。基板に使うなら、フットプリントを選んでください"));
            }
            if self.easyeda {
                if ui.button(i18n::tr("ファイルを選ぶ…")).on_hover_text(i18n::tr("EasyEDA でフットプリントを開いて「EasyEDA ソース」から保存した JSON を選びます。選ばないと仮のパッド (2.54mm の1列) になります。基板に使うなら必ず選んでください")).clicked()
                    && let Some(p) = rfd::FileDialog::new().add_filter("EasyEDA のフットプリント", &["json"]).pick_file()
                {
                    self.take_easyeda_footprint(&p);
                }
            } else if ui.button(i18n::tr("ファイルを選ぶ…")).on_hover_text(i18n::tr("対応する .kicad_mod ファイルを選びます。選ばないと仮のパッド (2.54mm の1列) になります。基板に使うなら必ず選んでください")).clicked()
                && let Some(p) = rfd::FileDialog::new().add_filter("KiCad フットプリント", &["kicad_mod"]).pick_file()
            {
                match std::fs::read_to_string(&p).map_err(|e| e.to_string()).and_then(|s| kicad::parse_footprint(&s)) {
                    Ok(fp) => {
                        self.fp_file = fp.name.clone();
                        self.fp = Some(fp);
                        self.msg.clear();
                    }
                    Err(e) => self.msg = format!("フットプリントを読めません: {e}"),
                }
            }
            if self.fp.is_some() && ui.small_button(i18n::tr("外す")).on_hover_text(i18n::tr("フットプリントを使わず、仮のパッドにします")).clicked() {
                self.fp = None;
            }
        });
        if !self.alone && self.fp.is_none() && !s.footprint.is_empty() {
            ui.small(if self.easyeda { i18n::trf!("EasyEDA の指定: {}", s.footprint) } else { i18n::trf!("KiCad の指定: {}", s.footprint) });
        }
    }

    /// The footprint of a file saved from EasyEDA.
    fn take_easyeda_footprint(&mut self, p: &std::path::Path) {
        match std::fs::read_to_string(p).map_err(|e| e.to_string()).and_then(|s| easyeda::read_footprint(&s)) {
            Ok(fp) => {
                self.fp_file = fp.name.clone();
                self.fp = Some(fp);
                self.msg.clear();
            }
            Err(e) => self.msg = format!("フットプリントを読めません: {e}"),
        }
    }

    /// What the last add did, and what went wrong.
    fn messages_ui(&self, ui: &mut egui::Ui) {
        if let Some(d) = &self.done {
            ui.colored_label(crate::theme::ok(), d);
        }
        if !self.msg.is_empty() {
            ui.colored_label(crate::theme::error(), &self.msg);
        }
    }
}

impl SchEditor {
    pub(super) fn open_kicad_import(&mut self) {
        let Some(p) = rfd::FileDialog::new()
            .add_filter("KiCad のライブラリ (.kicad_sym / .lib)、フットプリント (.kicad_mod) か、メーカーの zip", &["kicad_sym", "lib", "kicad_mod", "zip"])
            .pick_file()
        else {
            return;
        };
        self.open_kicad_import_file(&p);
    }

    pub(super) fn open_easyeda_import(&mut self) {
        if let Some(p) = rfd::FileDialog::new().add_filter("EasyEDA (Standard 版) のソース", &["json"]).pick_file() {
            self.open_kicad_import_file(&p);
        }
    }

    /// Opens the window on a KiCad library file (`--kicad-lib <file>` for screenshots, and the file dialog above).
    pub fn open_kicad_import_file(&mut self, p: &std::path::Path) {
        let p = p.to_path_buf();
        let is_zip = p.extension().is_some_and(|e| e.eq_ignore_ascii_case("zip"));
        let is_mod = p.extension().is_some_and(|e| e.eq_ignore_ascii_case("kicad_mod"));
        let easy = p.extension().is_some_and(|e| e.eq_ignore_ascii_case("json"));
        let mut alone = is_mod;
        let parsed = if easy {
            std::fs::read_to_string(&p).map_err(|e| format!("読み込み失敗: {e}")).and_then(|s| easyeda::read(&s)).map(|mut pkg| {
                if pkg.symbols.is_empty() {
                    // footprints alone: a symbol for each, from its pad numbers
                    alone = true;
                    (pkg.symbols, pkg.footprints) = pkg.footprints.into_iter().map(easyeda::alone).unzip();
                }
                pkg
            })
        } else if is_zip {
            kicad::read_package(&p)
        } else if is_mod {
            // a footprint alone: a symbol is made from its pad numbers
            std::fs::read_to_string(&p).map_err(|e| format!("読み込み失敗: {e}")).and_then(|s| kicad::parse_footprint(&s)).map(|fp| {
                let (sym, fp) = kicad::symbol_from_footprint(fp);
                kicad::KicadPackage { symbols: vec![sym], footprints: vec![fp], ..Default::default() }
            })
        } else {
            std::fs::read_to_string(&p)
                .map_err(|e| format!("読み込み失敗: {e}"))
                .and_then(|s| kicad::parse_symbol_file(&s))
                .map(|symbols| kicad::KicadPackage { symbols, ..Default::default() })
        };
        match parsed {
            Ok(pkg) => {
                let mut k = KicadImport {
                    file: p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
                    sel: None,
                    glyph: String::new(),
                    added: vec![],
                    done: None,
                    syms: pkg.symbols,
                    fp: None,
                    fp_file: String::new(),
                    use_step: pkg.step.is_some(),
                    step: pkg.step,
                    from_zip: is_zip,
                    easyeda: easy,
                    alone,
                    zip_fps: pkg.footprints,
                    filter: String::new(),
                    msg: pkg.warnings.join(" / "),
                };
                if k.syms.len() == 1 {
                    k.select(0);
                }
                self.kicad = Some(k);
            }
            Err(e) => self.status = format!("{} の取り込みに失敗: {e}", if easy { easyeda::SOURCE } else { "KiCad" }),
        }
    }

    /// Chooses the part of this name in the open window (`--kicad-lib FILE|PART`).
    pub fn choose_kicad_part(&mut self, name: &str) {
        if let Some(k) = self.kicad.as_mut()
            && let Some(i) = k.syms.iter().position(|s| s.name == name)
        {
            k.select(i);
        }
    }

    /// Takes the footprint of this EasyEDA file for the chosen part (`--kicad-lib FILE|PART|FOOTPRINT`).
    pub fn choose_import_footprint(&mut self, file: &str) {
        if let Some(k) = self.kicad.as_mut().filter(|_| !file.is_empty()) {
            k.take_easyeda_footprint(std::path::Path::new(file));
        }
    }

    pub(super) fn kicad_window(&mut self, ctx: &egui::Context) {
        let Some(mut k) = self.kicad.take() else { return };
        let mut open = true;
        let mut add = false;
        egui::Window::new(if k.easyeda { i18n::tr("EasyEDAから取り込み") } else { i18n::tr("KiCadから取り込み") }).open(&mut open).default_pos(crate::widgets::beside_panel()).default_width(720.0).default_height(560.0).vscroll(true).show(ctx, |ui| crate::widgets::window_body(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(i18n::trf!("{} ({} 個の部品)", k.file, k.syms.len()));
                crate::icons::help(ui, "ピン配置とフットプリントのパッドを取り込みます (zip なら、中の 3D モデルも)。記号の絵も、ピンの並びを合わせられれば取り込みます。シミュレーションモデルは取り込みません。");
                if k.easyeda {
                    crate::icons::help_small(ui, "自分で使う分だけに", "EasyEDA の記号とフットプリントは、EasyEDA の利用規約にしたがって自分の設計に使ってください。取り込んだ部品をほかの人に配るのは避けます。パッドの寸法は、データシートのランドの図と見比べてから使います");
                }
            });
            ui.separator();
            // a file with one part has nothing to choose from
            if k.syms.len() == 1 {
                add = k.part_ui(ui);
                return;
            }
            ui.horizontal_top(|ui| {
                ui.allocate_ui_with_layout(egui::vec2(LIST_W, LIST_H), egui::Layout::top_down(egui::Align::Min), |ui| {
                    ui.set_width(LIST_W);
                    k.list_ui(ui);
                });
                ui.separator();
                ui.vertical(|ui| add = k.part_ui(ui));
            });
        }));
        if add && let Some(s) = k.sel.and_then(|i| k.syms.get(i)) {
            match make_part(&k, s) {
                Err(e) => {
                    k.msg = e;
                    k.done = None;
                }
                Ok(def) => match part_lib::save(&self.lib.dir, &def) {
                    Ok(_) => {
                        self.reload_library();
                        k.msg.clear();
                        k.done = Some(format!("✔ ライブラリに追加しました: {}{}", def.name, if def.model3d.is_some() { " (3D の形つき)" } else { "" }));
                        k.added.push(def.name.clone());
                        self.status = format!("ライブラリに追加しました: {} ({}{})", def.name, s.source, if def.model3d.is_some() { "、3D の形つき" } else { "" });
                    }
                    Err(e) => {
                        k.msg = format!("保存失敗: {e}");
                        k.done = None;
                    }
                },
            }
        }
        if open {
            self.kicad = Some(k);
        }
    }
}

/// The part for the preview: with the footprint chosen so far (made-up pads without one), without the STEP model (slow to read).
fn make_symbol(k: &KicadImport, s: &KicadSymbol) -> Result<part_lib::PartDef, String> {
    let mut def = kicad::to_part(s, k.fp.as_ref())?;
    if !k.glyph.is_empty() {
        with_glyph(&mut def, &k.glyph);
    }
    Ok(def)
}

/// A chosen symbol wins over KiCad's drawing (a drawing turns the usual symbols off); the empty places it gave the pins go too.
fn with_glyph(def: &mut part_lib::PartDef, glyph: &str) {
    def.glyph = glyph.to_string();
    if def.symbol_art.take().is_some() {
        for p in &mut def.pins {
            p.gap = 0;
        }
    }
}

/// The part for the chosen symbol, with the footprint and (if asked for) the STEP model, checked.
fn make_part(k: &KicadImport, s: &KicadSymbol) -> Result<part_lib::PartDef, String> {
    let mut def = kicad::to_part(s, k.fp.as_ref())?;
    if !k.glyph.is_empty() {
        with_glyph(&mut def, &k.glyph);
    }
    if let (true, Some((_, bytes))) = (k.use_step, &k.step) {
        let mesh = crate::part_form::mesh_over_pads(bytes, &def).map_err(|e| format!("3D の形 (STEP) を読めません: {e}。チェックを外せば、3D の形なしで追加できます"))?;
        if def.height.is_none() {
            def.height = mesh.bounds().map(|(lo, hi)| ((hi[2] - lo[2]) * 100.0).round() / 100.0).filter(|h| *h > 0.0);
        }
        def.model3d = Some(mesh);
    }
    match def.validate().into_iter().find(|i| i.error) {
        Some(i) => Err(format!("{} に問題があります: {}", def.name, i.message)),
        None => Ok(def),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_makers_package_gives_a_part_with_its_footprint() {
        let lib = "EESchema-LIBRARY Version 2.3\nDEF D1 U 0 10 Y Y 1 F N\nF1 \"D1\" 0 0 60 H V C CNN\nF2 \"SOD27\" 0 0 60 H I C CNN\nDRAW\nX 1 1 0 0 300 R 59 59 1 1 U\nX 2 2 1800 0 300 L 59 59 1 1 U\nENDDRAW\nENDDEF\n";
        let fp = "(module D1 (pad 1 thru_hole rect (at 0 0) (size 1.3 1.3) (drill 0.8)) (pad 2 thru_hole circle (at 8.7 0) (size 1.3 1.3) (drill 0.8)))";
        let mut k = KicadImport {
            easyeda: false,
            file: "x.zip".into(),
            syms: kicad::parse_symbol_file(lib).unwrap(),
            fp: None,
            fp_file: String::new(),
            zip_fps: vec![kicad::parse_footprint(fp).unwrap()],
            step: None,
            from_zip: true,
            alone: false,
            use_step: false,
            filter: String::new(),
            sel: None,
            glyph: String::new(),
            added: vec![],
            done: None,
            msg: String::new(),
        };
        // drawn with nothing chosen and with the part chosen
        let ctx = egui::Context::default();
        for chosen in [false, true] {
            if chosen {
                k.select(0);
            }
            let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
                k.list_ui(ui);
                assert!(!k.part_ui(ui), "nothing is pressed");
            });
            out.textures_delta.clear();
        }
        assert_eq!(k.fp_file, "D1", "the only footprint of the zip goes with the symbol");
        let def = make_part(&k, &k.syms[0]).unwrap();
        assert_eq!((def.name.as_str(), def.pins.len(), def.footprint_name.as_deref()), ("D1", 2, Some("D1")));
        assert!(def.model3d.is_none());
    }
}
