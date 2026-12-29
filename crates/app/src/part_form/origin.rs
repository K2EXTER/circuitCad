//! Where each value of the form came from (候補 Q24): read from the PDF (with its page), worked out, typed or checked by the person,
//! or none of these yet. A small mark beside the box says it, and a button at the bottom goes through the ones still to check.
//! What is noted is kept with the value it was noted for: a value changed in any other way is "not checked" again by itself.

use super::datasheet_view::Target;
use super::ratings::ITEMS;
use super::{FormTab, PartForm, PkgKind};
use eframe::egui;
use serde::{Deserialize, Serialize};

/// A value of the form that a data sheet gives.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Field {
    /// A dimension, or one of the three greatest ratings.
    Of(Target),
    /// The pin table, as a whole.
    Pins,
    /// A row of the ratings by its id (`ratings.rs` `ITEMS`), other than the three.
    Rating(&'static str),
}

impl Field {
    /// The field of a row of the ratings.
    pub(super) fn rating(id: &'static str) -> Field {
        match id {
            "max_v" => Field::Of(Target::MaxV),
            "max_i" => Field::Of(Target::MaxI),
            "max_p" => Field::Of(Target::MaxP),
            id => Field::Rating(id),
        }
    }

    /// A name to keep it under in a file, and back (`keep.rs`).
    pub(super) fn key(self) -> &'static str {
        match self {
            Field::Of(t) => t.label(),
            Field::Pins => "pins",
            Field::Rating(id) => id,
        }
    }

    pub(super) fn from_key(key: &str) -> Option<Field> {
        if key == "pins" {
            return Some(Field::Pins);
        }
        Target::from_label(key).map(Field::Of).or_else(|| ITEMS.iter().find(|i| i.id == key).map(|i| Field::Rating(i.id)))
    }

    pub(super) fn label(self) -> &'static str {
        match self {
            Field::Of(t) => t.label(),
            Field::Pins => "ピン表",
            Field::Rating(id) => ITEMS.iter().find(|i| i.id == id).map_or("", |i| i.label),
        }
    }

    fn tab(self) -> FormTab {
        match self {
            Field::Pins => FormTab::Pins,
            Field::Rating(_) | Field::Of(Target::Name | Target::MaxV | Target::MaxI | Target::MaxP) => FormTab::Basic,
            Field::Of(_) => FormTab::Package,
        }
    }
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub enum Origin {
    /// Read from the open PDF: the page (from 0) and what is written there ("" = not one word).
    Pdf(usize, String),
    /// Not written in the sheet: worked out or copied, and how.
    Guess(String),
    /// Typed by the person, or looked at and found right.
    Hand,
    /// As the part was when it was opened from the library.
    Opened,
}

impl PartForm {
    /// The value of a field as text ("" = nothing in it).
    fn origin_value(&self, f: Field) -> String {
        match f {
            Field::Pins => self.pins_text.trim().to_string(),
            Field::Of(Target::Name) => self.name.trim().to_string(),
            Field::Of(Target::MaxV) => self.rt_v.trim().to_string(),
            Field::Of(Target::MaxI) => self.rt_i.trim().to_string(),
            Field::Of(Target::MaxP) => self.rt_p.trim().to_string(),
            Field::Of(Target::Height) if self.height == 0.0 => String::new(),
            Field::Of(t) => format!("{:.4}", self.field_value(t)),
            Field::Rating(id) => self.rt_text(id).trim().to_string(),
        }
    }

    pub(super) fn set_origin(&mut self, f: Field, origin: Origin) {
        let value = self.origin_value(f);
        self.origins.retain(|o| o.0 != f);
        self.origins.push((f, value, origin));
    }

    pub(super) fn by_hand(&mut self, f: Field) {
        self.set_origin(f, Origin::Hand);
    }

    /// Where the value that is in the field now came from (None = nobody has looked at it).
    pub(super) fn origin_of(&self, f: Field) -> Option<&Origin> {
        let o = self.origins.iter().find(|o| o.0 == f)?;
        (o.1 == self.origin_value(f)).then_some(&o.2)
    }

    /// The fields that are in use and hold a value, in the order of the tabs.
    pub(super) fn origin_fields(&self) -> Vec<Field> {
        let mut v: Vec<Field> = ITEMS.iter().filter(|i| self.rt_shows(i.id)).map(|i| Field::rating(i.id)).collect();
        v.push(Field::Pins);
        let own = self.by_numbers();
        v.extend(self.package_targets().into_iter().filter(|t| own || matches!(t, Target::Height | Target::BodyW | Target::BodyH)).map(Field::Of));
        v.retain(|f| !self.origin_value(*f).is_empty());
        v
    }

    fn to_check(&self, f: Field) -> bool {
        matches!(self.origin_of(f), None | Some(Origin::Guess(_)))
    }

    /// The fields whose values nobody has checked: neither read from the PDF nor typed.
    pub(super) fn unchecked(&self) -> Vec<Field> {
        self.origin_fields().into_iter().filter(|f| self.to_check(*f)).collect()
    }

    /// Notes the same origin for every field in use (a part opened from the library, or taken as the base of another).
    pub(super) fn all_origins(&mut self, origin: Origin) {
        for f in self.origin_fields() {
            self.set_origin(f, origin.clone());
        }
    }

    /// Another way of giving the distance of the rows: the numbers in the boxes change, where they came from does not.
    pub(super) fn set_apart(&mut self, by: super::pkg_dims::ApartBy) {
        let kept: Vec<(Field, Origin)> = [Target::Pitch, Target::Row, Target::Span, Target::SpanY].into_iter().filter_map(|t| Some((Field::Of(t), self.origin_of(Field::Of(t))?.clone()))).collect();
        self.apart_by = by;
        for (f, o) in kept {
            self.set_origin(f, o);
        }
    }

    /// 「確かめる欄」: the next one after the one shown last, on its tab.
    pub(super) fn next_unchecked(&mut self) {
        let list = self.unchecked();
        let all = self.origin_fields();
        let place = |f: &Field| all.iter().position(|g| g == f);
        let after = self.origin_at.as_ref().and_then(place);
        let next = list.iter().find(|f| after.is_none_or(|a| place(f) > Some(a))).or(list.first()).copied();
        self.origin_at = None;
        if let Some(f) = next {
            self.show_field(f);
        }
    }

    /// Opens the tab of a field and scrolls to it.
    pub(super) fn show_field(&mut self, f: Field) {
        self.tab = f.tab();
        (self.origin_at, self.origin_scroll) = (Some(f), true);
    }

    /// The mark beside a field: the page it was read from (a click goes there), 推定, ✓ (typed or checked), or ? (not checked; a
    /// click says it is right).
    pub(super) fn origin_mark(&mut self, ui: &mut egui::Ui, f: Field) {
        if self.origin_value(f).is_empty() {
            // (an empty box has no mark, but the card may point at it)
            if self.origin_at == Some(f) && self.origin_scroll {
                ui.scroll_to_cursor(Some(egui::Align::Center));
                self.origin_scroll = false;
            }
            return;
        }
        let origin = self.origin_of(f).cloned();
        let check = "押すと「確かめた」印 (✓) にします";
        let (text, color, tip) = match &origin {
            Some(Origin::Pdf(page, word)) => {
                let read = if word.is_empty() { i18n::trf!("PDF の p.{} から読んだ値です", page + 1) } else { i18n::trf!("PDF の p.{} の「{word}」から読んだ値です", page + 1) };
                let open = if self.sheet.has_doc() { i18n::tr("押すと、データシートの窓でそのページを開きます") } else { i18n::tr("データシートの PDF を開くと、ここからそのページへ行けます") };
                (format!("p.{}", page + 1), crate::theme::ok(), format!("{read}\n{open}"))
            }
            Some(Origin::Guess(how)) => (i18n::tr("推定").to_string(), crate::theme::warn(), format!("{}\n{}", i18n::trf!("データシートに書かれた数字そのものではありません: {}", i18n::tr_dyn(how)), i18n::tr(check))),
            Some(Origin::Hand) => ("✓".to_string(), ui.visuals().weak_text_color(), i18n::tr("手で入れたか、確かめた値です。押すと「未確認」に戻します").to_string()),
            Some(Origin::Opened) => ("・".to_string(), ui.visuals().weak_text_color(), format!("{}\n{}", i18n::tr("開いた部品に入っていた値のままです"), i18n::tr(check))),
            None => ("？".to_string(), crate::theme::warn(), format!("{}\n{}", i18n::tr("未確認: 例としてはじめから入っている値か、計算で入った値です。データシートで確かめてください"), i18n::tr(check))),
        };
        let r = ui.add(egui::Button::new(egui::RichText::new(text).small().color(color)).frame(false).min_size(egui::vec2(14.0, 0.0))).on_hover_text(tip);
        if self.origin_at == Some(f) {
            if self.origin_scroll {
                r.scroll_to_me(Some(egui::Align::Center));
                self.origin_scroll = false;
            }
            if self.to_check(f) {
                ui.painter().rect_stroke(r.rect.expand(3.0), 3.0, egui::Stroke::new(1.5, crate::theme::warn()), egui::StrokeKind::Outside);
            }
        }
        if r.clicked() {
            match origin {
                Some(Origin::Pdf(page, _)) => self.sheet.go_to_page(page),
                Some(Origin::Hand) => self.origins.retain(|o| o.0 != f),
                _ => self.by_hand(f),
            }
        }
    }

    /// The button of the bottom bar: how many values are still to check, and the way to the next one.
    pub(super) fn unchecked_button(&mut self, ui: &mut egui::Ui) {
        let list = self.unchecked();
        if list.is_empty() {
            return;
        }
        let names: Vec<&str> = list.iter().map(|f| i18n::tr(f.label())).collect();
        let tip = i18n::trf!("データシートから読んだのでも、手で入れたのでもない値が {} 個あります。押すたびに、次の欄へ移ります。合っていたら、欄の横の印を押すと ✓ になります。\n{}", list.len(), names.join("・"));
        if ui.button(i18n::trf!("未確認 {} →", list.len())).on_hover_text(tip).clicked() {
            self.next_unchecked();
        }
    }

    /// The package's numbers against what a drawing and a table of the sheet give for the same dimension: which are read, which
    /// were worked out from them. `before` holds the values from before they were put in.
    pub(super) fn note_package(&mut self, before: &[(Field, String)], given: &[(Target, Option<f64>, usize)]) {
        for t in self.package_targets() {
            let f = Field::Of(t);
            // (the drawing's distance of the rows is the one between the centres)
            let v = if matches!(t, Target::Row | Target::Span | Target::SpanY) { self.centres(t) } else { self.field_value(t) };
            let read = given.iter().find(|g| g.0 == t && g.1.is_some_and(|x| (x - v).abs() < 1e-6));
            if let Some(g) = read {
                self.set_origin(f, Origin::Pdf(g.2, String::new()));
            } else if before.iter().find(|b| b.0 == f).is_none_or(|b| b.1 != self.origin_value(f)) {
                self.set_origin(f, Origin::Guess("データシートの寸法表の数字から計算した値".into()));
            }
        }
    }

    /// The values now, to tell later which ones were changed.
    pub(super) fn origin_values(&self) -> Vec<(Field, String)> {
        self.package_targets().into_iter().map(|t| (Field::Of(t), self.origin_value(Field::Of(t)))).collect()
    }

    fn centres(&self, t: Target) -> f64 {
        match t {
            Target::Row => self.row,
            Target::Span => self.span,
            _ => self.span_y,
        }
    }

    /// The package kinds whose pads come from the numbers and can carry an exposed pad.
    pub(super) fn takes_thermal(&self) -> bool {
        matches!(self.pkg, PkgKind::Dual | PkgKind::Quad)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::part_form::pkg_dims::ApartBy;

    #[test]
    fn a_new_form_is_all_unchecked_and_typing_settles_one() {
        let mut f = PartForm { rt_v: "40".into(), ..Default::default() };
        let all = f.unchecked().len();
        assert_eq!(all, f.origin_fields().len());
        f.put_field(Target::Pitch, 0.65);
        f.by_hand(Field::Of(Target::Pitch));
        assert_eq!(f.origin_of(Field::Of(Target::Pitch)), Some(&Origin::Hand));
        assert_eq!(f.unchecked().len(), all - 1);
        // changed by a template afterwards: nobody has looked at this one
        f.pitch = 1.27;
        assert_eq!(f.origin_of(Field::Of(Target::Pitch)), None);
        // an empty rating is not a value to check
        assert!(f.origin_fields().contains(&Field::Of(Target::MaxV)));
        f.rt_v.clear();
        assert!(!f.origin_fields().contains(&Field::Of(Target::MaxV)));
    }

    #[test]
    fn the_button_goes_round_the_unchecked_ones() {
        let mut f = PartForm { rt_v: "40".into(), ..Default::default() };
        let n = f.unchecked().len();
        let mut seen = vec![];
        for _ in 0..n {
            f.next_unchecked();
            seen.push(f.origin_at.unwrap());
        }
        assert_eq!(seen, f.unchecked(), "each once, in the order of the tabs");
        assert_eq!(f.tab, FormTab::Package);
        f.next_unchecked();
        assert_eq!((f.origin_at, f.tab), (Some(seen[0]), FormTab::Basic), "round again");
        // the one shown is settled: on to the one after it
        f.by_hand(seen[0]);
        f.next_unchecked();
        assert_eq!(f.origin_at, Some(seen[1]));
        f.all_origins(Origin::Hand);
        f.next_unchecked();
        assert_eq!(f.origin_at, None);
    }

    #[test]
    fn the_way_of_measuring_keeps_the_mark() {
        let mut f = PartForm { tht: false, ..Default::default() };
        f.set_pkg(PkgKind::Dual);
        f.set_origin(Field::Of(Target::Row), Origin::Pdf(3, "5.4".into()));
        f.set_apart(ApartBy::Outer);
        assert!(matches!(f.origin_of(Field::Of(Target::Row)), Some(Origin::Pdf(3, _))));
        // the pad length moves the centres, not the outside distance that was read
        f.put_field(Target::PadLen, f.len + 0.3);
        assert!(matches!(f.origin_of(Field::Of(Target::Row)), Some(Origin::Pdf(3, _))));
    }

    #[test]
    fn a_drawing_is_read_and_a_sum_is_not() {
        let mut f = PartForm { tht: false, ..Default::default() };
        f.set_pkg(PkgKind::Dual);
        let before = f.origin_values();
        let same = f.width;
        (f.pitch, f.row, f.len) = (0.65, 5.8, 1.45);
        f.note_package(&before, &[(Target::Pitch, Some(0.65), 20), (Target::Row, None, 20)]);
        assert_eq!(f.origin_of(Field::Of(Target::Pitch)), Some(&Origin::Pdf(20, String::new())));
        assert!(matches!(f.origin_of(Field::Of(Target::Row)), Some(Origin::Guess(_))));
        // not touched and not in the drawing: still nobody's
        assert_eq!((f.width, f.origin_of(Field::Of(Target::PadWidth))), (same, None));
    }

    #[test]
    fn a_field_has_a_name_to_keep() {
        let mut f = PartForm { rt_v: "1".into(), rt_t: "150".into(), body_on: true, height: 1.0, ..Default::default() };
        f.set_pkg(PkgKind::Quad);
        (f.thermal_on, f.quad_side) = (true, 2);
        for g in f.origin_fields() {
            assert_eq!(Field::from_key(g.key()), Some(g));
        }
    }
}
