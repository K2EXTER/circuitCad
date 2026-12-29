//! Selection, hit testing and edit operations on the sheet.

use super::*;

impl SchEditor {
    /// Selects the part with this number (for scripts and screenshots). False if there is none.
    /// The parts named, chosen together (those not on the sheet shown are left out).
    pub fn select_parts(&mut self, refdes: &[&str]) {
        let sel: Vec<Sel> = self.sch.components.iter().enumerate().filter(|(_, c)| refdes.contains(&c.refdes.as_str())).map(|(i, _)| Sel::Comp(i)).collect();
        self.set_selection(sel);
        self.panel_tab = PanelTab::Draw;
    }

    pub fn select_part(&mut self, refdes: &str) -> bool {
        match self.sch.components.iter().position(|c| c.refdes == refdes) {
            Some(i) => {
                self.set_selection(vec![Sel::Comp(i)]);
                self.panel_tab = PanelTab::Draw;
                true
            }
            None => false,
        }
    }

    /// Opens a part form; one that is open already is kept as a draft first.
    pub(super) fn open_form(&mut self, form: PartForm) {
        if self.in_desk {
            self.status = i18n::tr("モデルの図を描いているあいだは、ほかの部品を作れません。先に部品へ戻ってください").to_string();
            return;
        }
        self.put_form_away();
        self.form = Some(form);
    }

    /// Closes the part form, keeping what is in it (also when the program closes).
    /// Returns whether there is a draft of it.
    pub fn put_form_away(&mut self) -> bool {
        let mut kept = false;
        self.fold_desk();
        if let Some(f) = self.form.take()
            && let Some(name) = self.part_drafts.put_away(&f)
        {
            let name = if name.is_empty() { i18n::tr("名前なし").to_string() } else { name };
            self.status = i18n::trf!("作りかけの部品 ({name}) を残しました。「部品を作る…」の下の「作りかけの部品」から続きを開けます");
            kept = true;
        }
        if let Some(e) = &self.part_drafts.error {
            self.status = i18n::trf!("作りかけの部品を残せませんでした: {e}");
        }
        kept
    }

    /// Opens a part half made (`part_form/keep.rs`).
    pub fn resume_form(&mut self, id: &str) {
        self.put_form_away();
        match self.part_drafts.resume(id) {
            Ok(f) => self.form = Some(f),
            Err(e) => self.status = i18n::trf!("作りかけの部品を開けませんでした: {e}"),
        }
    }

    /// `--form-arrange`: the form's pins laid out by what they do.
    pub fn arrange_form_pins(&mut self) {
        if let Some(f) = self.form.as_mut() {
            f.arrange_pins();
        }
    }

    /// `--form-try [open]`: the form's part in its usual circuit, and that circuit opened.
    pub fn try_form_part(&mut self, open: bool) {
        if let Some(f) = self.form.as_mut() {
            f.try_part();
            if open && let Some(t) = f.take_try() {
                self.open_try(t);
            }
        }
    }

    /// `--form-paste FILE`: a copied pin table in the form's paste window.
    pub fn paste_pins_in_form(&mut self, text: String) {
        if let Some(f) = self.form.as_mut() {
            f.paste_pins(text);
        }
    }

    /// `--form-pkg KIND`: the form's package kind, for a screenshot.
    pub fn set_form_pkg(&mut self, kind: &str) {
        if let Some(f) = self.form.as_mut() {
            f.example_package(kind);
        }
    }

    /// Opens the new-part form (for scripts and screenshots).
    /// Switches the open new-part form to a tab (`--form-tab <name>`).
    pub fn set_form_tab(&mut self, name: &str) {
        if let Some(f) = self.form.as_mut() {
            f.show_tab(name);
        }
    }

    /// `--form-art <file>`: the drawn symbol and the hand-drawn silk of a part file (or of a file with only those two) into the
    /// open form, with the drawing's picking tool on (for a screenshot).
    pub fn form_art_from_file(&mut self, path: &str) {
        let Some(f) = self.form.as_mut() else { return };
        let read = std::fs::read_to_string(path).map_err(|e| e.to_string()).and_then(|t| serde_json::from_str::<serde_json::Value>(&t).map_err(|e| e.to_string()));
        let read = read.and_then(|v| {
            let art = v.get("symbol_art").cloned().map(serde_json::from_value::<sch_core::symbol_art::SymArt>).transpose().map_err(|e| e.to_string())?;
            let silk = v.get("silk").cloned().map(serde_json::from_value::<Vec<part_lib::SilkShape>>).transpose().map_err(|e| e.to_string())?;
            Ok((art, silk))
        });
        match read {
            Ok((art, silk)) => {
                f.sym_art = art.unwrap_or_default();
                f.sym_draw.tool = crate::part_form::DrawTool::Select;
                // the first piece picked, its corners shown
                f.sym_draw.sel = if f.sym_art.shapes.is_empty() { vec![] } else { vec![0] };
                f.silk = silk.unwrap_or_default();
            }
            Err(e) => eprintln!("--form-art {path}: {e}"),
        }
    }

    /// Shows a template of the open form's "かんたん作成" (`--form-template <id>`, an id of `tabs.rs` `TEMPLATES`).
    pub fn set_form_template(&mut self, id: &str) {
        if let Some(f) = self.form.as_mut() {
            f.show_template(id);
        }
    }

    /// Opens a library part in the part form (`--edit-part <name>`, as its 編集 button does).
    pub fn edit_part_in_form(&mut self, name: &str) {
        if let Some(d) = self.library.iter().find(|d| d.name.eq_ignore_ascii_case(name)).cloned() {
            self.open_form(crate::part_form::PartForm::from_def(&d));
        }
    }

    /// A new part from a library part in the part form (`--base-part <name>`, as its 「元にして作る…」 button does).
    pub fn base_part_in_form(&mut self, name: &str) {
        if let Some(d) = self.library.iter().find(|d| d.name.eq_ignore_ascii_case(name)).cloned() {
            self.open_form(crate::part_form::PartForm::based_on(&d));
        }
    }

    /// `--form-save-ask`: the open form as its save button leaves it when the library has the part.
    pub fn form_save_ask(&mut self) {
        if let Some(f) = self.form.as_mut() {
            f.ask_to_save(&self.library);
        }
    }

    /// Builds the open form's 3D shape from its template with SolidCraft (`--form-shape`, for screenshots).
    pub fn form_shape_from_template(&mut self) {
        if let Some(f) = self.form.as_mut() {
            f.sc_msg = Some(f.shape_from_template());
        }
    }

    /// `--form-pad-edit [pin]`: the open form's pads on the picture editor, that pin picked.
    pub fn form_pad_edit(&mut self, pin: Option<&str>) {
        if let Some(f) = self.form.as_mut() {
            f.pad_edit_from_args(pin);
        }
    }

    /// Reads a STEP file into the open new-part form (`--form-step <file>`).
    pub fn load_step_into_form(&mut self, path: &std::path::Path) {
        if let Some(f) = self.form.as_mut() {
            f.load_step(path);
        }
    }

    /// Opens a data sheet PDF beside the open new-part form (`--form-pdf <file>`).
    pub fn load_pdf_into_form(&mut self, path: &std::path::Path) {
        if let Some(f) = self.form.as_mut() {
            f.sheet.load(path);
        }
    }

    /// The open new-part form's name (`--form-name`: the part number a data sheet's table is read for).
    pub fn name_form(&mut self, name: &str) {
        if let Some(f) = self.form.as_mut() {
            f.name = name.to_string();
        }
    }

    /// Searches the data sheet window of the open new-part form (`--form-find <text>`).
    /// The data sheet window's reading guide at step `k` (from 1; `--form-guide`, Q10).
    pub fn guide_in_form_pdf(&mut self, k: usize) {
        if let Some(f) = self.form.as_mut() {
            f.sheet.open_guide(k.saturating_sub(1));
        }
    }

    pub fn find_in_form_pdf(&mut self, text: &str) {
        if let Some(f) = self.form.as_mut() {
            f.sheet.find(text);
        }
    }

    /// Reads a table of the form's data sheet (`--form-table page,x0,y0,x1,y1`, points, page from 1).
    pub fn table_in_form_pdf(&mut self, spec: &str) {
        let v: Vec<f32> = spec.split(',').filter_map(|t| t.trim().parse().ok()).collect();
        if let (Some(f), [p, x0, y0, x1, y1]) = (self.form.as_mut(), v.as_slice()) {
            f.sheet.open_table_at((*p as usize).saturating_sub(1), datasheet::Rect { x0: *x0, y0: *y0, x1: *x1, y1: *y1 });
        }
    }

    /// Cuts an outline drawing out of the form's data sheet for SolidCraft (`--form-drawing top|side "page,x0,y0,x1,y1"`, for screenshots).
    pub fn drawing_in_form_pdf(&mut self, view: &str, spec: &str) {
        let v: Vec<f32> = spec.split(',').filter_map(|t| t.trim().parse().ok()).collect();
        let view = if view == "side" { crate::part_form::SolidCraftView::Side } else { crate::part_form::SolidCraftView::Top };
        if let (Some(f), [p, x0, y0, x1, y1]) = (self.form.as_mut(), v.as_slice()) {
            f.sheet.cut_drawing_at(view, (*p as usize).saturating_sub(1), datasheet::Rect { x0: *x0, y0: *y0, x1: *x1, y1: *y1 });
            f.take_drawing_now();
        }
    }

    /// Reads the PC hole layout in "page,x0,y0,x1,y1" (page from 1, PDF points) of the form's PDF into the pad editor
    /// (`--form-holes`, for screenshots).
    pub fn holes_in_form_pdf(&mut self, spec: &str) {
        let v: Vec<f32> = spec.split(',').filter_map(|t| t.trim().parse().ok()).collect();
        if let (Some(f), [p, x0, y0, x1, y1]) = (self.form.as_mut(), v.as_slice()) {
            f.holes_now((*p as usize).saturating_sub(1), datasheet::Rect { x0: *x0, y0: *y0, x1: *x1, y1: *y1 });
        }
    }

    /// Makes the draft from the whole data sheet and puts all of it in (`--form-draft`, for screenshots).
    pub fn draft_in_form(&mut self, package: Option<&str>) {
        if let Some(f) = self.form.as_mut() {
            f.draft_all(package);
        }
    }

    /// Opens the big window of the cut-out drawing (`--drawing-big`, for screenshots).
    pub fn drawing_big_in_form(&mut self) {
        if let Some(f) = self.form.as_mut() {
            f.drawing_big_for_screenshot();
        }
    }

    /// Reads a graph of the form's data sheet (`--form-graph "page|x=..|y=..|pts=x:y,.."`, for screenshots).
    pub fn graph_in_form_pdf(&mut self, spec: &str) {
        if let Some(f) = self.form.as_mut() {
            f.sheet.graph_for_screenshot(spec);
        }
    }

    /// "グラフから読む" of a field (`--form-graph-for DarlHfe`, for screenshots): the PDF goes to that field's graph.
    pub fn graph_for_in_form_pdf(&mut self, name: &str) {
        if let Some(f) = self.form.as_mut() {
            f.graph_for(name);
        }
    }

    /// A section's 「表とグラフから全部読む」 in the form (`--form-graph-all bjt`).
    pub fn graph_all_in_form_pdf(&mut self, section: &str) {
        if let Some(f) = self.form.as_mut() {
            f.graph_all_for(section);
        }
    }

    /// The form's model of a section put to use and the part saved into `dir` (`--form-save dir`); prints the file or why not.
    pub fn save_form_part(&mut self, section: &str, dir: &std::path::Path) -> bool {
        let Some(f) = self.form.as_mut() else { return false };
        match f.use_model_and_save(section, dir) {
            Ok(p) => {
                println!("saved {}", p.display());
                true
            }
            Err(e) => {
                eprintln!("not saved: {e}");
                false
            }
        }
    }

    /// 「推奨の周辺部品」 of the form read from its PDF (`--form-companions`): what was found, on stderr.
    pub fn companions_in_form(&mut self) {
        let Some(f) = self.form.as_mut() else { return };
        f.fill_companions_from_pdf();
        for (ok, line) in &f.companions_msg {
            eprintln!("{} {line}", if *ok { "ok" } else { "no" });
        }
        eprintln!("companions:\n{}", f.companions_text);
    }

    /// Fills the form's MOSFET section from its PDF's table and fits it (`--form-mos-pdf`, for screenshots).
    pub fn mos_from_form_pdf(&mut self) {
        if let Some(f) = self.form.as_mut() {
            f.mos_from_pdf_and_fit();
        }
    }

    /// The transistor section of the form read from its PDF's table and fitted (`--form-bjt-pdf`), or filled with the
    /// 2N3904 example and fitted (`--form-bjt-example`).
    pub fn bjt_in_form(&mut self, from_pdf: bool) {
        if let Some(f) = self.form.as_mut() {
            if from_pdf {
                f.bjt_from_pdf_and_fit();
            } else {
                f.bjt_example_and_fit();
            }
        }
    }

    /// The op-amp or regulator box of the form made: "opamp" (the LM358 example), "opamp-pdf" (read from the form's PDF),
    /// "fixed" (LM7805), "adj" (LM317), "opto" (PC817), "photodiode" (BPW34) or "darlington" (TIP120). The symbol is set
    /// so that the box is the one shown.
    /// The regulator's voltage versions of the form's PDF made at once (`--form-variants [DIR]`): without `dir` the form shows
    /// what it made and saves nothing (for screenshots; None), with it the parts are saved there and each printed (Some(saved
    /// them all)).
    pub fn variants_in_form(&mut self, dir: Option<&std::path::Path>) -> Option<bool> {
        let f = self.form.as_mut()?;
        f.reg_variants_and_make_all();
        // a screenshot only shows what was made: nothing goes into the library
        let Some(dir) = dir else {
            f.batch.clear();
            return None;
        };
        if f.batch.is_empty() {
            eprintln!("not saved: {}", f.reg_message());
            return Some(false);
        }
        let mut ok = true;
        for d in std::mem::take(&mut f.batch) {
            match part_lib::save(dir, &d) {
                Ok(p) => println!("saved {} ({})", p.display(), d.description),
                Err(e) => {
                    eprintln!("not saved: {}: {e}", d.name);
                    ok = false;
                }
            }
        }
        eprintln!("{}", f.reg_message());
        Some(ok)
    }

    /// The electrolytic capacitor's lineup table of the form's PDF read, with these part numbers checked (`--form-lineup [PN,PN]`).
    pub fn lineup_in_form(&mut self, parts: &str) {
        if let Some(f) = self.form.as_mut() {
            let parts: Vec<&str> = parts.split(',').map(str::trim).filter(|p| !p.is_empty()).collect();
            // a coil's form reads the inductor table, else the capacitor's
            if f.pas_kind == part_lib::passive::PassiveKind::Inductor {
                f.coil_lineup_read_and_pick(&parts);
            } else {
                f.lineup_read_and_pick(&parts);
            }
        }
    }

    pub fn linear_in_form(&mut self, what: &str) {
        if let Some(f) = self.form.as_mut() {
            match what {
                "opamp" | "opamp-pdf" => {
                    f.glyph = "opamp".into();
                    if what == "opamp" { f.opamp_example_and_make() } else { f.opamp_from_pdf_and_make() }
                }
                "opto" => f.opto_example_and_make(),
                "photodiode" => {
                    f.glyph = "photodiode".into();
                    f.photodiode_example_and_make();
                }
                "darlington" => f.darlington_example_and_fit(),
                "bead" | "choke" => {
                    f.emi_example_and_make(what == "choke");
                    if let Err(e) = f.emi_apply() {
                        eprintln!("not applied: {e}");
                    }
                }
                // the thermistor (--new-part resistor), crystal and TVS (--new-part diode) boxes, the model put into ②
                "ntc" | "ntc-pdf" | "crystal" | "tvs" | "tvs-pdf" | "relay" | "zener" | "comparator" | "zener-pdf" | "comparator-pdf" => {
                    use crate::part_form::simple_kinds::Simple;
                    let k = match what {
                        "ntc" | "ntc-pdf" => Simple::Ntc,
                        "crystal" => Simple::Crystal,
                        "relay" => Simple::Relay,
                        "zener" | "zener-pdf" => Simple::Zener,
                        "comparator" | "comparator-pdf" => Simple::Comparator,
                        _ => Simple::Tvs,
                    };
                    match what {
                        "crystal" => {
                            (f.glyph, f.prefix) = ("crystal".into(), "Y".into());
                            f.pins_text = "1 X1
2 GND
3 X2
4 GND".into();
                        }
                        "tvs" | "tvs-pdf" => f.glyph = "tvs".into(),
                        "relay" => f.relay_pins(),
                        _ => {}
                    }
                    if what == "tvs-pdf" {
                        f.tvs_from_pdf_and_make();
                    } else if what == "ntc-pdf" {
                        f.ntc_from_pdf_and_make();
                    } else if what.ends_with("-pdf") {
                        f.simple_from_pdf_and_make(k);
                    } else {
                        f.simple_example_and_make(k);
                    }
                    if let Err(e) = f.simple_apply_pub(k) {
                        eprintln!("not applied: {e}");
                    }
                }
                // the voltage reference and SET-pin LDO boxes with their example's pins, the model put into ②
                "buck" => {
                    f.buck_pins();
                    f.buck_example_and_make();
                    if let Err(e) = f.buck_apply() {
                        eprintln!("not applied: {e}");
                    }
                }
                "reference" | "setldo" => {
                    use crate::part_form::refldo::RefLdo;
                    let k = if what == "reference" { RefLdo::Reference } else { RefLdo::SetLdo };
                    f.refldo_pins(k);
                    f.refldo_example_and_make(k);
                    if let Err(e) = f.refldo_apply(k) {
                        eprintln!("not applied: {e}");
                    }
                }
                _ => {
                    f.glyph = "regulator".into();
                    f.regulator_example_and_make(what == "adj");
                }
            }
        }
    }

    /// The form's op amp and regulator models measured against their boxes (`--form-measure`, M3).
    pub fn measure_in_form(&mut self) {
        if let Some(f) = self.form.as_mut() {
            f.measure_models();
        }
    }

    /// The logic IC box with the half adder, applied (`--form-logic-example`, with `--new-part ic`).
    pub fn logic_in_form(&mut self, counter: bool) {
        if let Some(f) = self.form.as_mut() {
            f.logic_example(counter);
        }
    }

    /// Waits for a click in the data sheet window for a field of the form (`--form-pick <field name>`).
    pub fn pick_in_form_pdf(&mut self, label: &str) {
        if let Some(f) = self.form.as_mut()
            && let Some(t) = crate::part_form::PickTarget::from_label(label)
        {
            f.sheet.start_pick(t);
        }
    }

    /// Opens the new-part form already set to a kind of part (`--new-part <kind>`).
    pub fn open_part_form_for(&mut self, kind: &str) {
        self.open_form(PartForm::for_type(kind));
        self.panel_tab = PanelTab::Draw;
    }

    pub(super) fn comp_at(&self, g: (f32, f32)) -> Option<usize> {
        self.sch.components.iter().enumerate().rev().find_map(|(i, c)| {
            let rel = (g.0 - c.pos.0 as f32, g.1 - c.pos.1 as f32);
            // on the part as it is drawn (its lines, its body and a margin around them), not anywhere in its extent
            let l = rot_f(rel, (4 - c.rot % 4) % 4);
            sch_core::symbol_shapes::shapes_hit(c, l, sch_core::symbol_shapes::PICK_MARGIN).then_some(i)
        })
    }

    pub(super) fn pick(&self, g: (f32, f32)) -> Option<Sel> {
        if let Some(i) = self.comp_at(g) {
            return Some(Sel::Comp(i));
        }
        if let Some(i) = self.sch.labels.iter().position(|l| (l.pos.0 as f32 - g.0).abs() < 0.8 && (l.pos.1 as f32 - g.1).abs() < 0.6) {
            return Some(Sel::Label(i));
        }
        if let Some(i) = self.sch.ports.iter().position(|p| (p.pos.0 as f32 - g.0).abs() < 0.8 && (p.pos.1 as f32 - g.1).abs() < 0.6) {
            return Some(Sel::Port(i));
        }
        let d = |w: &Wire| {
            let (a, b) = ((w.a.0 as f32, w.a.1 as f32), (w.b.0 as f32, w.b.1 as f32));
            let (dx, dy) = (b.0 - a.0, b.1 - a.1);
            let l2 = dx * dx + dy * dy;
            let t = if l2 == 0.0 { 0.0 } else { (((g.0 - a.0) * dx + (g.1 - a.1) * dy) / l2).clamp(0.0, 1.0) };
            ((g.0 - a.0 - t * dx).powi(2) + (g.1 - a.1 - t * dy).powi(2)).sqrt()
        };
        if let Some(i) = self.sch.wires.iter().position(|w| d(w) < 0.3) {
            return Some(Sel::Wire(i));
        }
        self.sch.buses.iter().position(|w| d(w) < 0.4).map(Sel::Bus)
    }

    pub(super) fn is_sel(&self, s: Sel) -> bool {
        self.selected == Some(s) || self.multi.contains(&s)
    }

    pub(super) fn set_selection(&mut self, items: Vec<Sel>) {
        if items.len() == 1 {
            self.selected = Some(items[0]);
            self.multi.clear();
        } else {
            self.selected = None;
            self.multi = items;
        }
    }

    /// Objects touched by the box (grid coordinates). `crossing`: any overlap counts, otherwise
    /// the object must lie completely inside.
    pub(super) fn objects_in_box(&self, a: (f32, f32), b: (f32, f32), crossing: bool) -> Vec<Sel> {
        let (lo, hi) = ((a.0.min(b.0), a.1.min(b.1)), (a.0.max(b.0), a.1.max(b.1)));
        let mut out = vec![];
        for (i, c) in self.sch.components.iter().enumerate() {
            let (x0, x1, y0, y1) = comp_extents(c);
            let pts: Vec<(f32, f32)> = [(x0, y0), (x1, y0), (x1, y1), (x0, y1)]
                .iter()
                .map(|&p| {
                    let w = rot_f(p, c.rot % 4);
                    (w.0 + c.pos.0 as f32, w.1 + c.pos.1 as f32)
                })
                .collect();
            let (bl, bh) = (
                (pts.iter().map(|p| p.0).fold(f32::MAX, f32::min), pts.iter().map(|p| p.1).fold(f32::MAX, f32::min)),
                (pts.iter().map(|p| p.0).fold(f32::MIN, f32::max), pts.iter().map(|p| p.1).fold(f32::MIN, f32::max)),
            );
            let hit = if crossing { bl.0 <= hi.0 && bh.0 >= lo.0 && bl.1 <= hi.1 && bh.1 >= lo.1 } else { rect_contains(lo, hi, bl) && rect_contains(lo, hi, bh) };
            if hit {
                out.push(Sel::Comp(i));
            }
        }
        for (i, w) in self.sch.wires.iter().enumerate() {
            let (pa, pb) = ((w.a.0 as f32, w.a.1 as f32), (w.b.0 as f32, w.b.1 as f32));
            let hit = if crossing { segment_hits_rect(pa, pb, lo, hi) } else { rect_contains(lo, hi, pa) && rect_contains(lo, hi, pb) };
            if hit {
                out.push(Sel::Wire(i));
            }
        }
        for (i, w) in self.sch.buses.iter().enumerate() {
            let (pa, pb) = ((w.a.0 as f32, w.a.1 as f32), (w.b.0 as f32, w.b.1 as f32));
            let hit = if crossing { segment_hits_rect(pa, pb, lo, hi) } else { rect_contains(lo, hi, pa) && rect_contains(lo, hi, pb) };
            if hit {
                out.push(Sel::Bus(i));
            }
        }
        for (i, l) in self.sch.labels.iter().enumerate() {
            if rect_contains(lo, hi, (l.pos.0 as f32, l.pos.1 as f32)) {
                out.push(Sel::Label(i));
            }
        }
        for (i, p) in self.sch.ports.iter().enumerate() {
            if rect_contains(lo, hi, (p.pos.0 as f32, p.pos.1 as f32)) {
                out.push(Sel::Port(i));
            }
        }
        out
    }

    /// Would a part of this kind, placed at `pos` with `rot`, overlap another part? `ignore` lists
    /// parts that are being moved themselves. Parts overlap by their boxes; ground and power symbols (meant to sit on a pin end or a
    /// wire next to a part) overlap each other by their boxes, and a part when their connection point is inside the part's box (on
    /// its edge, at a pin end, is fine).
    pub(super) fn would_overlap(&self, kind: Kind, ext: (f32, f32, f32, f32), pos: Pt, rot: u8, ignore: &[usize]) -> bool {
        let b = symbol_box(ext, pos, rot);
        let power = kind.is_power_symbol();
        self.sch.components.iter().enumerate().any(|(j, o)| {
            if ignore.contains(&j) {
                return false;
            }
            let ob = symbol_box(comp_extents(o), o.pos, o.rot);
            match (power, o.kind.is_power_symbol()) {
                (false, false) | (true, true) => boxes_overlap(b, ob),
                (true, false) => point_inside(pos, ob),
                (false, true) => point_inside(o.pos, b),
            }
        })
    }

    /// Rotate a part a quarter turn unless that would put it on top of another part.
    pub(super) fn rotate_comp(&mut self, i: usize) {
        let c = &self.sch.components[i];
        let next = (c.rot + 1) % 4;
        if self.would_overlap(c.kind, comp_extents(c), c.pos, next, &[i]) {
            self.status = "回すと他の部品と重なるので、回せません".into();
        } else {
            // the labels set on the pins turn with the part: each goes to where its pin ends up
            let before = self.sch.components[i].pins();
            let carried: Vec<(usize, String)> = self
                .attached_labels(i)
                .into_iter()
                .filter_map(|l| before.iter().find(|p| p.1 == self.sch.labels[l].pos).map(|p| (l, p.0.clone())))
                .collect();
            let carried_ports: Vec<(usize, String)> = self
                .attached_ports(i)
                .into_iter()
                .filter_map(|l| before.iter().find(|p| p.1 == self.sch.ports[l].pos).map(|p| (l, p.0.clone())))
                .collect();
            self.sch.components[i].rot = next;
            let after = self.sch.components[i].pins();
            for (l, pin) in carried {
                if let Some(p) = after.iter().find(|p| p.0 == pin) {
                    self.sch.labels[l].pos = p.1;
                }
            }
            for (l, pin) in carried_ports {
                if let Some(p) = after.iter().find(|p| p.0 == pin) {
                    self.sch.ports[l].pos = p.1;
                }
            }
            // wires ending on the pins follow them
            let moved: Vec<(Pt, Pt)> = before.iter().filter_map(|b| after.iter().find(|a| a.0 == b.0).map(|a| (b.1, a.1))).collect();
            self.sch.wires = super::stretch::stretch_wires(&self.sch.wires, &moved, &[]);
        }
    }

    /// Net labels that sit on a pin of part `i` and on no wire end: they belong to the part and move with it.
    pub(super) fn attached_labels(&self, i: usize) -> Vec<usize> {
        let pins: Vec<Pt> = self.sch.components[i].pins().into_iter().map(|p| p.1).collect();
        let on_wire = |p: Pt| self.sch.wires.iter().any(|w| w.a == p || w.b == p);
        self.sch.labels.iter().enumerate().filter(|(_, l)| pins.contains(&l.pos) && !on_wire(l.pos)).map(|(k, _)| k).collect()
    }

    /// Sheet ports that sit on a pin of part `i` and on no wire end: like net labels, they move with the part.
    pub(super) fn attached_ports(&self, i: usize) -> Vec<usize> {
        let pins: Vec<Pt> = self.sch.components[i].pins().into_iter().map(|p| p.1).collect();
        let on_wire = |p: Pt| self.sch.wires.iter().any(|w| w.a == p || w.b == p);
        self.sch.ports.iter().enumerate().filter(|(_, l)| pins.contains(&l.pos) && !on_wire(l.pos)).map(|(k, _)| k).collect()
    }

    pub(super) fn start_group_drag(&mut self, anchor: Pt) {
        self.drag_from = Some(self.sch.clone());
        let mut g = GroupDrag { anchor, comps: vec![], wires: vec![], labels: vec![], ports: vec![], buses: vec![] };
        for s in &self.multi {
            match *s {
                Sel::Comp(i) => g.comps.push((i, self.sch.components[i].pos)),
                Sel::Wire(i) => g.wires.push((i, self.sch.wires[i].a, self.sch.wires[i].b)),
                Sel::Label(i) => g.labels.push((i, self.sch.labels[i].pos)),
                Sel::Bus(i) => g.buses.push((i, self.sch.buses[i].a, self.sch.buses[i].b)),
                Sel::Port(i) => g.ports.push((i, self.sch.ports[i].pos)),
            }
        }
        // the labels set on the pins of the moved parts go along, unless they are selected themselves
        for s in &self.multi {
            if let Sel::Comp(i) = *s {
                for l in self.attached_labels(i) {
                    if !g.labels.iter().any(|(k, _)| *k == l) {
                        g.labels.push((l, self.sch.labels[l].pos));
                    }
                }
                for p in self.attached_ports(i) {
                    if !g.ports.iter().any(|(k, _)| *k == p) {
                        g.ports.push((p, self.sch.ports[p].pos));
                    }
                }
            }
        }
        let comps: Vec<usize> = g.comps.iter().map(|c| c.0).collect();
        self.begin_stretch(&comps);
        self.gdrag = Some(g);
    }

    pub(super) fn delete_selected(&mut self) {
        if !self.multi.is_empty() {
            let mut comps: Vec<usize> = vec![];
            let mut ports: Vec<usize> = vec![];
            let (mut wires, mut labels, mut buses) = (vec![], vec![], vec![]);
            for s in self.multi.drain(..) {
                match s {
                    Sel::Comp(i) => comps.push(i),
                    Sel::Wire(i) => wires.push(i),
                    Sel::Label(i) => labels.push(i),
                    Sel::Bus(i) => buses.push(i),
                    Sel::Port(i) => ports.push(i),
                }
            }
            for (v, n) in [(&mut comps, 0), (&mut wires, 1), (&mut labels, 2), (&mut buses, 3)] {
                v.sort_unstable_by(|a, b| b.cmp(a));
                for &i in v.iter() {
                    match n {
                        0 if i < self.sch.components.len() => drop(self.sch.components.remove(i)),
                        1 if i < self.sch.wires.len() => drop(self.sch.wires.remove(i)),
                        2 if i < self.sch.labels.len() => drop(self.sch.labels.remove(i)),
                        3 if i < self.sch.buses.len() => drop(self.sch.buses.remove(i)),
                        _ => {}
                    }
                }
            }
            ports.sort_unstable_by(|a, b| b.cmp(a));
            for i in ports.iter().copied() {
                if i < self.sch.ports.len() {
                    self.sch.ports.remove(i);
                }
            }
            if !ports.is_empty() {
                self.sch.refresh_sheet_symbols();
            }
            self.selected = None;
            return;
        }
        match self.selected.take() {
            Some(Sel::Comp(i)) => drop(self.sch.components.remove(i)),
            Some(Sel::Wire(i)) => drop(self.sch.wires.remove(i)),
            Some(Sel::Label(i)) => drop(self.sch.labels.remove(i)),
            Some(Sel::Bus(i)) => drop(self.sch.buses.remove(i)),
            Some(Sel::Port(i)) => {
                self.sch.ports.remove(i);
                self.sch.refresh_sheet_symbols();
            }
            None => {}
        }
    }

    pub(super) fn add_wire(&mut self, a: Pt, b: Pt) {
        if a == b {
            return;
        }
        let new = if a.0 == b.0 || a.1 == b.1 {
            vec![Wire { a, b }]
        } else {
            let m = (b.0, a.1);
            vec![Wire { a, b: m }, Wire { a: m, b }]
        };
        self.sch.wires.extend(new.iter().cloned());
        // overlapping wires along the same line become one, and wires are cut where something joins them partway
        if self.sch.join_wires(&new) {
            // the wires are renumbered: a picked wire would now point at another one
            let wire = |s: &Sel| matches!(s, Sel::Wire(_));
            if self.selected.as_ref().is_some_and(wire) {
                self.selected = None;
            }
            self.multi.retain(|s| !wire(s));
        }
    }

    /// A bus line from `a` to `b` (bent like a wire when the two points are not level or plumb).
    pub(super) fn add_bus(&mut self, a: Pt, b: Pt) {
        if a == b {
            return;
        }
        if a.0 == b.0 || a.1 == b.1 {
            self.sch.buses.push(Wire { a, b });
        } else {
            let m = (b.0, a.1);
            self.sch.buses.push(Wire { a, b: m });
            self.sch.buses.push(Wire { a: m, b });
        }
    }

    /// The text of the label the Label tool puts at `at` now, or `None` when there is nothing (more) to put. A bus label
    /// (`D[0..7]`) goes onto a bus line as it is; anywhere else it gives the members one after another (D0, D1, ...). With
    /// `label_step` the number at the end of the text is counted up after each label.
    pub(super) fn next_label(&mut self, at: Pt) -> Option<String> {
        let text = self.label_text.trim().to_string();
        if text.is_empty() {
            return None;
        }
        if sch_core::is_bus_label(&text) {
            if self.sch.buses.iter().any(|w| on_seg(at, w.a, w.b)) {
                return Some(text);
            }
            if self.label_k_text != text {
                self.label_k_text = text.clone();
                self.label_k = 0;
            }
            let m = sch_core::bus_member(&text, self.label_k);
            match &m {
                Some(_) => self.label_k += 1,
                None => self.status = format!("{text} のメンバーは全部付けました。バスの線の上をクリックすると、バスの名前を付けられます"),
            }
            return m;
        }
        if self.label_step {
            let digits = text.chars().rev().take_while(|c| c.is_ascii_digit()).count();
            if digits > 0 && digits < text.len() {
                let (base, n) = text.split_at(text.len() - digits);
                if let Ok(n) = n.parse::<u64>() {
                    self.label_text = format!("{base}{}", n + 1);
                }
            }
        }
        Some(text)
    }
}

/// Whether `p` lies on the segment `a`-`b`.
fn on_seg(p: Pt, a: Pt, b: Pt) -> bool {
    let cross = (b.0 - a.0) as i64 * (p.1 - a.1) as i64 - (b.1 - a.1) as i64 * (p.0 - a.0) as i64;
    cross == 0 && p.0 >= a.0.min(b.0) && p.0 <= a.0.max(b.0) && p.1 >= a.1.min(b.1) && p.1 <= a.1.max(b.1)
}

/// Is `p` strictly inside the box (xmin, xmax, ymin, ymax)? A point on its edge is not.
fn point_inside(p: Pt, b: (f32, f32, f32, f32)) -> bool {
    const EPS: f32 = 1e-3;
    let (x, y) = (p.0 as f32, p.1 as f32);
    x > b.0 + EPS && x < b.1 - EPS && y > b.2 + EPS && y < b.3 - EPS
}
