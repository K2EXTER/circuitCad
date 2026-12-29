//! Making a part from one that is there (候補 Q20): 「これを元に作る…」 fills the form from a library part, without what is that part's
//! alone (its number, data sheet, shop numbers), and says what is still the first one's. And before a part is saved (候補 Q21): the
//! parts of the library that are the same, to use one of them instead of making it twice (`part_lib::similar`).

use super::*;
use part_lib::similar::{Same, Similar, similar};

/// The parts like the one in the form, and what it was when they were looked for.
#[derive(Default)]
pub struct Doubles {
    key: String,
    pub found: Vec<Similar>,
    /// The part whose saving waits for the person's choice.
    pub asking: Option<Box<PartDef>>,
}

impl PartForm {
    /// A new part's form with everything of `def` that another part can share: pins, symbol, package, model and ratings.
    pub fn based_on(def: &PartDef) -> PartForm {
        let mut def = def.clone();
        let from = def.name.clone();
        // the first part's alone
        def.shops.clear();
        def.sheet = None;
        def.datasheet.clear();
        if def.value.as_deref() == Some(from.as_str()) {
            def.value = None;
        }
        // a symbol told by the first part's name ("2N3904" is an NPN) is no longer told by the new one's
        if def.glyph.is_empty() {
            def.glyph = def.symbol().inferred_glyph().to_string();
        }
        // where the model comes from says that it was copied (it goes when the model's text is changed: `parse.rs`)
        if let Some(m) = def.sim.as_mut() {
            let note = format!("{from} のモデルの写し");
            let o = m.origin.get_or_insert(sch_core::ModelOrigin { kind: sch_core::OriginKind::Generic, source: String::new() });
            o.source = if o.source.is_empty() { note } else { format!("{note} (元の出どころ: {})", o.source) };
        }
        let mut f = PartForm::from_def(&def);
        f.name.clear();
        f.all_origins(super::origin::Origin::Guess(format!("元にした部品 {from} の値の写し")));
        f.copy_of = Some(from);
        f
    }

    /// What is still the first part's, in words for the person.
    fn still_shared(&self, def: &PartDef) -> Vec<&'static str> {
        let Some(o) = &self.orig else { return vec![] };
        let mut v = vec![];
        if def.description == o.description {
            v.push("説明");
        }
        if def.datasheet.trim().is_empty() {
            v.push("データシートの URL (空)");
        }
        if o.ratings.is_some() && def.ratings == o.ratings {
            v.push("定格");
        }
        if o.sim.is_some() && def.sim.as_ref().map(|m| &m.text) == o.sim.as_ref().map(|m| &m.text) {
            v.push("シミュレーションモデル");
        }
        v
    }

    /// The line under the tabs of a part made from another: what to change.
    pub(super) fn copy_note(&self, ui: &mut egui::Ui, built: &Result<PartDef, String>) {
        let Some(from) = &self.copy_of else { return };
        let shared = built.as_ref().map(|d| self.still_shared(d)).unwrap_or_default();
        let text = if shared.is_empty() { i18n::trf!("「{from}」を元に作っています") } else { i18n::trf!("「{from}」を元に作っています。まだ元のまま: {}", shared.iter().map(|s| i18n::tr_dyn(s)).collect::<Vec<_>>().join("・")) };
        let colour = if shared.is_empty() { crate::theme::info() } else { crate::theme::warn() };
        ui.add(egui::Label::new(egui::RichText::new(text).color(colour)).wrap()).on_hover_text(i18n::tr("ピン・記号・部品の形・モデル・定格を写しました。型番・データシート・店の番号は写していません。定格とモデルは型番ごとに違うので、新しい部品のデータシートの値に直してください"));
    }

    /// Looks for the parts like the one in the form, when it has changed.
    pub(super) fn look_for_doubles(&mut self, built: &Result<PartDef, String>, library: &[PartDef]) {
        let Ok(d) = built else {
            self.doubles.found.clear();
            self.doubles.key.clear();
            return;
        };
        let r = d.ratings.as_ref();
        let key = format!("{}|{}|{:?}|{:?}|{:?}|{}", d.name, d.category, d.package, d.pins.iter().map(|p| (&p.number, &p.name)).collect::<Vec<_>>(), r.map(|r| (r.v_max, r.i_max, r.p_max)), library.len());
        if key != self.doubles.key {
            self.doubles.found = if d.name.trim().is_empty() { vec![] } else { similar(d, library, self.editing()) };
            self.doubles.key = key;
        }
    }

    /// Whether the library has the very part: saving asks first.
    fn has_double(&self) -> bool {
        self.doubles.found.iter().any(|s| s.same <= Same::Part)
    }

    /// The question as a press of the save button brings it up (`--form-save-ask`, for screenshots).
    pub fn ask_to_save(&mut self, library: &[PartDef]) {
        let built = self.to_def();
        self.look_for_doubles(&built, library);
        _ = self.ask_about_doubles(built.ok());
    }

    /// In the save bar: how many parts are like this one, their names in the hover.
    pub(super) fn doubles_note(&self, ui: &mut egui::Ui) {
        if self.doubles.found.is_empty() {
            return;
        }
        let lines: Vec<String> = self.doubles.found.iter().take(12).map(|s| format!("{}  {}", s.name, i18n::tr(why(s.same)))).collect();
        let colour = if self.has_double() { crate::theme::warn() } else { crate::theme::info() };
        ui.colored_label(colour, if self.has_double() { i18n::tr("同じ部品がもうあります").to_string() } else { i18n::trf!("似た部品 {} 個", self.doubles.found.len()) }).on_hover_text(lines.join("\n"));
    }

    /// The part to save, or none yet when the library has it already and the person has to choose.
    pub(super) fn ask_about_doubles(&mut self, saved: Option<PartDef>) -> Option<PartDef> {
        if saved.is_some() && !self.has_double() {
            return saved;
        }
        if let Some(d) = saved {
            self.doubles.asking = Some(Box::new(d));
        }
        None
    }

    /// The question before a part is saved that is in the library. Returns the part when it is to be saved all the same.
    pub(super) fn doubles_window(&mut self, ctx: &egui::Context) -> Option<PartDef> {
        let def = self.doubles.asking.take()?;
        let same: Vec<Similar> = self.doubles.found.iter().filter(|s| s.same <= Same::Part).cloned().collect();
        let replaces = same.iter().find(|s| s.same == Same::Name).map(|s| s.name.clone());
        let (mut open, mut save, mut done) = (true, false, false);
        egui::Window::new(i18n::tr("同じ部品がもうあります")).open(&mut open).collapsible(false).resizable(false).default_width(440.0).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).show(ctx, |ui| {
            egui::Grid::new("part_doubles").num_columns(3).striped(true).show(ui, |ui| {
                for s in same.iter().take(8) {
                    ui.label(egui::RichText::new(&s.name).strong());
                    ui.label(i18n::tr(why(s.same)));
                    if ui.button(i18n::tr("これを使う")).on_hover_text(i18n::tr("新しい部品は保存せずにこの窓とフォームを閉じ、ライブラリのこの部品を選びます。入れた内容は残りません")).clicked() {
                        self.request = Some(FormRequest::Use(s.name.clone()));
                        done = true;
                    }
                    ui.end_row();
                }
            });
            ui.add_space(crate::theme::SPACE_S);
            ui.horizontal(|ui| {
                if ui.button(i18n::tr("名前を変える")).on_hover_text(i18n::tr("保存せずに「① 基本」の部品名に戻ります。パッケージやメーカーを名前に付けると、見分けられます (例: LM358_DIP-8)")).clicked() {
                    self.tab = FormTab::Basic;
                    done = true;
                }
                let (label, tip) = match &replaces {
                    Some(n) => (i18n::tr("上書きする"), i18n::trf!("ライブラリの「{n}」を、いまの内容で置き換えます。前の内容には戻せません。回路図に置いた部品は、そのまま残ります")),
                    None => (i18n::tr("別の部品として追加"), i18n::tr("名前が違うので、もう 1 つの部品としてライブラリに増やします").to_string()),
                };
                if ui.button(label).on_hover_text(tip).clicked() {
                    (save, done) = (true, true);
                }
            });
        });
        if save {
            return Some(*def);
        }
        if open && !done {
            self.doubles.asking = Some(def);
        }
        None
    }
}

fn why(s: Same) -> &'static str {
    match s {
        Same::Name => "名前が同じ",
        Same::Part => "型番とパッドが同じ",
        Same::OtherPackage => "型番が同じで、パッケージが違う",
        Same::Alike => "ピン・パッド・定格が同じで、型番が違う",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn part(name: &str) -> PartDef {
        part_lib::EXAMPLES.iter().map(|e| serde_json::from_str::<PartDef>(e.1).unwrap()).find(|d| d.name == name).unwrap()
    }

    #[test]
    fn a_part_made_from_another_takes_its_shape_and_not_its_name() {
        let base = part("2N3904");
        let mut f = PartForm::based_on(&base);
        assert!(f.name.is_empty() && f.datasheet.is_empty() && f.editing().is_none(), "a new part");
        f.name = "MYT1".into();
        let d = f.to_def().unwrap();
        assert_eq!((&d.pins, d.package.clone(), d.default_value()), (&base.pins, base.package.clone(), "MYT1".to_string()));
        assert_eq!(d.glyph, "npn", "the symbol is not told by the name any more");
        assert!(d.shops.is_empty() && d.sheet.is_none());
        let (m, bm) = (d.sim.as_ref().unwrap(), base.sim.as_ref().unwrap());
        assert_eq!(m.text, bm.text);
        assert!(m.origin.as_ref().unwrap().source.starts_with("2N3904 のモデルの写し"), "{:?}", m.origin);
        // what is still the first one's, until it is changed
        assert!(f.still_shared(&d).contains(&"定格") && f.still_shared(&d).contains(&"シミュレーションモデル"));
        f.rt_i = "0.5".into();
        assert!(!f.still_shared(&f.to_def().unwrap()).contains(&"定格"));
    }

    #[test]
    fn saving_a_part_that_is_there_asks_first() {
        let lib = [part("2N3904")];
        let mut f = PartForm::based_on(&lib[0]);
        f.name = "2n3904".into();
        let built = f.to_def();
        f.look_for_doubles(&built, &lib);
        assert!(f.ask_about_doubles(built.clone().ok()).is_none() && f.doubles.asking.is_some());
        // another name, still the same figures: said, not asked
        f.doubles.asking = None;
        f.name = "MYT1".into();
        let built = f.to_def();
        f.look_for_doubles(&built, &lib);
        assert_eq!(f.doubles.found[0].same, Same::Alike);
        assert!(f.ask_about_doubles(built.ok()).is_some());
        // the part being edited is saved over itself without a question
        let mut e = PartForm::from_def(&lib[0]);
        let built = e.to_def();
        e.look_for_doubles(&built, &lib);
        assert!(e.ask_about_doubles(built.ok()).is_some());
    }
}
