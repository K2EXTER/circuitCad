//! The data sheet's own pads for a shape the form's boxes cannot say (候補 Q3): a row of leads and a tab (DPAK, D2PAK, SOT-223,
//! TO-263-5) and a QFN whose sides are not alike. They go into the pad editor (`padedit.rs`) as a list, to be seen against the
//! figure.

use super::PartForm;
use super::draft::FormDraft;
use datasheet::draft::same_package;
use datasheet::land::LandPattern;
use pcb_core::package::{PackageSpec, PadSpec};

fn pad(pin: impl ToString, x: f64, y: f64, w: f64, h: f64) -> PadSpec {
    let round = |v: f64| (v * 1000.0).round() / 1000.0;
    PadSpec { pin: pin.to_string(), x: round(x), y: round(y), shape: "rect".into(), w, h, r: 0.0, drill: None, slot: 0.0, slot_v: false, poly: vec![] }
}

/// The pads of a land pattern with a tab or with unlike sides, numbered as the built-in outlines are; None for another. The leads of
/// a tabbed one point left, 1 at the top; of two the middle one is cut, so that they are 1 and 3 and the tab 2 (TO-252). `last` is
/// the pin of the tab of more leads, or of the exposed pad.
pub(super) fn pads_of(l: &LandPattern, last: &str) -> Option<Vec<PadSpec>> {
    let pitch = l.pitch?;
    if let Some(t) = l.tab {
        let n = l.pins as usize;
        // about the middle of the whole
        let half = (l.pad_l / 2.0 + t.dist + t.across / 2.0) / 2.0;
        let mut v: Vec<PadSpec> = (0..n).map(|i| pad(if n == 2 { 2 * i + 1 } else { i + 1 }, -half + l.pad_l / 2.0, ((n - 1) as f64 / 2.0 - i as f64) * pitch, l.pad_l, l.pad_w)).collect();
        v.push(pad(if n == 2 { "2" } else { last }, half - t.across / 2.0, 0.0, t.across, t.along));
        return Some(v);
    }
    let ((left, top, span_y), span_x) = (l.sides?, l.row?);
    let along = |n: u32, i: u32| ((n - 1) as f64 / 2.0 - i as f64) * pitch;
    // 1 at the top of the left side, counter-clockwise
    let mut v: Vec<PadSpec> = vec![];
    let mut put = |x: f64, y: f64, w: f64, h: f64| v.push(pad(v.len() + 1, x, y, w, h));
    (0..left).for_each(|i| put(-span_x / 2.0, along(left, i), l.pad_l, l.pad_w));
    (0..top).for_each(|i| put(-along(top, i), -span_y / 2.0, l.pad_w, l.pad_l));
    (0..left).for_each(|i| put(span_x / 2.0, -along(left, i), l.pad_l, l.pad_w));
    (0..top).for_each(|i| put(along(top, i), span_y / 2.0, l.pad_w, l.pad_l));
    if let Some((w, h)) = l.ep {
        v.push(pad(last, 0.0, 0.0, w, h));
    }
    Some(v)
}

impl FormDraft {
    /// The chosen package's land pattern when it has a tab or unlike sides.
    pub(super) fn shaped_land(&self) -> Option<&LandPattern> {
        let p = self.packages.get(self.package)?;
        let pads = |l: &LandPattern| l.pins + u32::from(l.tab.is_some() || l.ep.is_some());
        // (a middle lead that is cut, and the tab, are counted among the pins or not)
        let fits = |l: &LandPattern| p.pins.is_none_or(|n| n == l.pins || n == pads(l));
        self.lands.iter().find(|l| (l.tab.is_some() || l.sides.is_some()) && l.family.is_some_and(|f| same_package(f, p.family)) && fits(l))
    }
}

impl PartForm {
    /// Puts the pads of such a land pattern in the pad editor, with a pin for the tab or the exposed pad if the table has none.
    pub(super) fn apply_shaped_land(&mut self, name: &str, l: &LandPattern) -> Option<String> {
        let numbers: Vec<String> = self.pins_text.lines().filter_map(|l| l.split_whitespace().next().map(str::to_string)).collect();
        let big = numbers.iter().find(|n| n.eq_ignore_ascii_case("tab") || n.eq_ignore_ascii_case("ep")).cloned().or_else(|| super::draft::exposed_pad_pin(&self.pins_text)).unwrap_or_else(|| (l.pins + 1).to_string());
        let pads = pads_of(l, &big)?;
        let edit = super::padedit::PadEdit::from_package(&PackageSpec::Explicit { pads: pads.clone(), holes: vec![] }, name).ok()?;
        self.fp_preset.clear();
        self.tht = false;
        self.pad_edit = Some(edit);
        if pads.iter().any(|p| p.pin == big) && !numbers.contains(&big) {
            if !self.pins_text.is_empty() && !self.pins_text.ends_with('\n') {
                self.pins_text.push('\n');
            }
            self.pins_text += &format!("{big} {}", if l.tab.is_some() { "TAB" } else { "EP" });
        }
        Some(format!("パッケージ: {name}、パッドは推奨ランドパターン (p.{}) の図から {} 個 ({})。「④ 部品の形」の「絵で直す」に入れたので、図と見比べてください", l.page + 1, pads.len(), describe(l)))
    }
}

/// The sizes in words, for the draft window and what was done.
pub(super) fn describe(l: &LandPattern) -> String {
    let pitch = l.pitch.unwrap_or(0.0);
    match (l.tab, l.sides) {
        (Some(t), _) => i18n::trf!("足 {} 本 {:.2} × {:.2} mm・間 {:.2} mm、タブ {:.2} × {:.2} mm、足とタブの中心の間 {:.2} mm", l.pins, l.pad_l, l.pad_w, pitch, t.across, t.along, t.dist),
        (_, Some((left, top, span))) => i18n::trf!("左右 {left}・上下 {top} 本ずつ {:.2} × {:.2} mm・ピッチ {:.2} mm、中心の間は左右 {:.2}・上下 {:.2} mm", l.pad_l, l.pad_w, pitch, l.row.unwrap_or(0.0), span),
        _ => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use datasheet::land_sides::Tab;

    /// onsemi's D2PAK: the same pads as the built-in TO-263, which was typed from that figure.
    #[test]
    fn a_tab_read_off_the_figure_is_the_built_in_outline() {
        let l = LandPattern { family: Some("d2pak"), pins: 2, pad_l: 3.504, pad_w: 1.016, pitch: Some(5.08), tab: Some(Tab { across: 8.38, along: 10.49, dist: 10.213 }), ..Default::default() };
        let built = PackageSpec::Explicit { pads: pads_of(&l, "9").unwrap(), holes: vec![] }.build("X").unwrap();
        let known = pcb_core::footprints::get("TO-263").unwrap();
        for k in &known.pads {
            let b = built.pads.iter().find(|p| p.pin == k.pin).unwrap();
            assert!((b.pos.x - k.pos.x).abs() < 0.002 && (b.pos.y - k.pos.y).abs() < 0.002 && b.shape == k.shape, "{} {b:?} {k:?}", k.pin);
        }
        assert_eq!(built.pads.len(), known.pads.len());
    }

    #[test]
    fn five_leads_and_a_tab_and_a_rectangular_qfn_go_into_the_form() {
        let l = LandPattern { page: 3, family: Some("to-263"), pins: 5, pad_l: 3.5, pad_w: 1.0, pitch: Some(1.7), tab: Some(Tab { across: 8.4, along: 10.5, dist: 10.2 }), ..Default::default() };
        let mut f = PartForm { name: "REG5".into(), pins_text: "1 VIN\n2 OUT\n3 GND\n4 FB\n5 EN".into(), ..Default::default() };
        assert!(f.apply_shaped_land("TO-263-5", &l).unwrap().contains("6 個"));
        assert!(f.pins_text.ends_with("5 EN\n6 TAB"));
        let fp = f.to_def().unwrap().package.build("X").unwrap();
        assert_eq!(fp.pads.len(), 6);
        // 6 left and right, 4 top and bottom, with an exposed pad
        let q = LandPattern { family: Some("qfn"), pins: 20, pad_l: 0.8, pad_w: 0.25, pitch: Some(0.5), row: Some(3.4), quad: true, ep: Some((2.0, 3.0)), sides: Some((6, 4, 4.4)), ..Default::default() };
        let v = pads_of(&q, "21").unwrap();
        let at = |n: &str| v.iter().find(|p| p.pin == n).map(|p| (p.x, p.y)).unwrap();
        assert_eq!((v.len(), at("1"), at("6"), at("7"), at("11"), at("17"), at("20"), at("21")), (21, (-1.7, 1.25), (-1.7, -1.25), (-0.75, -2.2), (1.7, -1.25), (0.75, 2.2), (-0.75, 2.2), (0.0, 0.0)));
        assert_eq!(pads_of(&LandPattern { pins: 8, pitch: Some(1.27), row: Some(5.4), ..Default::default() }, "9"), None);
    }
}
