//! "穴の図から読む": the pads of a through-hole part from its PC hole layout in the data sheet (`datasheet::holes`). The holes are
//! read off the drawing dragged round in the data sheet window and open in the pad editor (`padedit.rs`) to be checked against
//! the drawing; when the drawing's scale cannot be had from its numbers the person types the distance of the two nearest holes.

use super::PartForm;
use datasheet::holes::HoleLayout;
use eframe::egui;
use pcb_core::package::{PackageSpec, PadSpec};

/// What came of the last reading: where it was read (to read it again with a length), and the message for the person.
#[derive(Default)]
pub struct HoleRead {
    pub at: Option<(usize, datasheet::Rect)>,
    pub msg: Option<Result<String, String>>,
    /// The distance of the two nearest holes (mm) typed to read the drawing again.
    pub pitch: f64,
}

/// The pads of the holes: each hole's printed number, a filled one without a number a fixing lug ("MP"), the rest numbered after
/// the highest number read, row by row from the top left. The copper ring is 0.3 mm wide, narrower where the holes stand close
/// (0.4 mm of copper gap kept, at least 0.15 mm of ring); pin 1 is square to mark it.
pub fn pads_from_holes(l: &HoleLayout) -> Vec<PadSpec> {
    let mut next = l.holes.iter().filter_map(|h| h.pin.as_ref()?.parse::<u32>().ok()).max().unwrap_or(0) + 1;
    let mut order: Vec<usize> = (0..l.holes.len()).collect();
    order.sort_by(|&a, &b| (-l.holes[a].y).total_cmp(&-l.holes[b].y).then(l.holes[a].x.total_cmp(&l.holes[b].x)));
    let mut pins = vec![String::new(); l.holes.len()];
    for &i in &order {
        let h = &l.holes[i];
        pins[i] = match &h.pin {
            Some(p) => p.clone(),
            None if h.filled => "MP".into(),
            None => {
                next += 1;
                (next - 1).to_string()
            }
        };
    }
    l.holes
        .iter()
        .enumerate()
        .map(|(i, h)| {
            // the room to the nearest other hole's edge
            let room = l.holes.iter().enumerate().filter(|(j, _)| *j != i).map(|(_, o)| (h.x - o.x).hypot(h.y - o.y) - o.d / 2.0 - h.d / 2.0).fold(f64::MAX, f64::min);
            let ring = ((room - 0.4) / 2.0).clamp(0.15, 0.3);
            let w = ((h.d + 2.0 * ring) * 100.0).round() / 100.0;
            PadSpec { pin: pins[i].clone(), x: h.x, y: h.y, shape: if pins[i] == "1" { "rect" } else { "circle" }.into(), w, h: 0.0, r: 0.0, drill: Some(h.d), slot: 0.0, slot_v: false, poly: vec![] }
        })
        .collect()
}

/// The message for what was read: how many holes, where the scale came from, what to check.
pub fn summary(l: &HoleLayout) -> String {
    let n = l.holes.len();
    let unnumbered = l.holes.iter().filter(|h| h.pin.is_none() && !h.filled).count();
    let drawn = l.holes.iter().filter(|h| !h.d_printed).count();
    let mut s = if l.scaled_by.is_empty() {
        i18n::trf!("穴を {n} 個読みました (縮尺は入れた長さから)。")
    } else {
        i18n::trf!("穴を {n} 個読みました (縮尺は図の寸法 {} から)。", l.scaled_by.join("・"))
    };
    if unnumbered > 0 {
        s += &i18n::trf!("番号の読めない穴 {unnumbered} 個に、続きの番号を付けました。");
    }
    if drawn > 0 {
        s += &i18n::trf!("穴の径が書かれていない穴 {drawn} 個は、図の円の大きさから測りました。");
    }
    if !l.unmatched.is_empty() {
        s += &i18n::trf!("図の寸法 {} は、どの穴の間の長さにも合いません (図が縮尺どおりでないかもしれません)。", l.unmatched.join("・"));
    }
    s + i18n::tr("データシートの図と見比べて、位置・径・番号を直してください。")
}

impl PartForm {
    /// Reads the hole layout in `area` of `page` (from 0) and takes it at once (`--form-holes`, for screenshots).
    pub fn holes_now(&mut self, page: usize, area: datasheet::Rect) {
        self.sheet.read_holes_at(page, area, None);
        self.take_pdf_holes();
    }

    /// Takes the holes read in the data sheet window into the pad editor.
    pub(super) fn take_pdf_holes(&mut self) {
        let Some(read) = self.sheet.take_holes() else { return };
        self.hole_read.at = Some((read.page, read.area));
        match read.layout {
            Ok(l) => {
                // the length to read it again by starts at the nearest two holes' distance as read
                let near = l.holes.iter().enumerate().flat_map(|(i, a)| l.holes[i + 1..].iter().map(move |c| (a.x - c.x).hypot(a.y - c.y))).fold(f64::MAX, f64::min);
                if near < f64::MAX {
                    self.hole_read.pitch = (near * 20.0).round() / 20.0;
                }
                let pads = pads_from_holes(&l);
                match super::padedit::PadEdit::from_package(&PackageSpec::Explicit { pads, holes: vec![] }, self.name.trim()) {
                    Ok(e) => {
                        self.pad_edit = Some(e);
                        self.hole_read.msg = Some(Ok(summary(&l)));
                    }
                    Err(e) => self.hole_read.msg = Some(Err(e)),
                }
            }
            Err(e) => self.hole_read.msg = Some(Err(i18n::tr_dyn(&e).to_string())),
        }
    }

    /// The button that starts it, and the message of the last reading with the length to read it again by.
    pub(super) fn hole_read_ui(&mut self, ui: &mut egui::Ui) {
        let has_pdf = self.sheet.has_doc();
        if crate::widgets::unless(ui, (!has_pdf).then_some("先に「データシート (PDF) を開く…」で、穴の図が載っている PDF を開いてください"), egui::Button::new(i18n::tr("穴の図から読む…")))
            .on_hover_text(i18n::tr("スイッチ・コネクタ・リレーなど足の通る部品の「穴の図」(PC Hole Layout・取付穴寸法図) を、データシートの窓で囲んで読みます。図の中の円を穴とし、穴の間の寸法の数字から縮尺を、「6−φ1.4」のような書き込みから穴の径を、そばの番号からピン番号を取ります。読めたパッドは「絵で直す」で開くので、図と見比べて直してください"))
            .clicked()
        {
            self.sheet.start_hole_cut();
        }
    }

    /// The message of the last reading, under the pad section's buttons.
    pub(super) fn hole_read_msg_ui(&mut self, ui: &mut egui::Ui) {
        let Some(msg) = self.hole_read.msg.clone() else { return };
        ui.horizontal_wrapped(|ui| {
            match &msg {
                Ok(m) => ui.colored_label(crate::theme::info(), m),
                Err(e) => ui.colored_label(crate::theme::error(), i18n::trf!("穴の図を読めません: {e}")),
            };
            if ui.small_button("×").on_hover_text(i18n::tr("この知らせを閉じます")).clicked() {
                self.hole_read.msg = None;
            }
        });
        let Some((page, area)) = self.hole_read.at else { return };
        ui.horizontal(|ui| {
            ui.label(i18n::tr("いちばん近い 2 つの穴の間"));
            if self.hole_read.pitch <= 0.0 {
                self.hole_read.pitch = 2.54;
            }
            ui.add(egui::DragValue::new(&mut self.hole_read.pitch).speed(0.01).range(0.1..=50.0).suffix(" mm").max_decimals(2))
                .on_hover_text(i18n::tr("図の寸法から縮尺が取れないときや、縮尺どおりでない図のとき、いちばん近い 2 つの穴の中心の間の長さ (ピッチ) をデータシートの図から入れます"));
            if ui.button(i18n::tr("この長さで読み直す")).on_hover_text(i18n::tr("同じ囲みの穴の図を、この長さを縮尺にして読み直します")).clicked() {
                self.sheet.read_holes_at(page, area, Some(self.hole_read.pitch));
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use datasheet::holes::Hole;

    fn hole(x: f64, y: f64, d: f64, pin: Option<&str>, filled: bool) -> Hole {
        Hole { x, y, d, d_printed: true, pin: pin.map(str::to_string), filled, at: (0.0, 0.0) }
    }

    /// The pads of what was read: numbers kept, a filled lug without one is MP, a hole without one gets the next number; pin 1
    /// square; the ring is narrowed where the holes stand close.
    #[test]
    fn the_holes_read_become_pads() {
        let l = HoleLayout {
            holes: vec![hole(-2.0, 0.0, 0.9, Some("1"), false), hole(0.0, 0.0, 0.9, None, false), hole(1.4, 0.0, 0.9, Some("2"), false), hole(6.0, 0.0, 1.8, None, true)],
            mm_per_pt: 0.25,
            scaled_by: vec!["4".into()],
            unmatched: vec![],
        };
        let p = pads_from_holes(&l);
        let names: Vec<&str> = p.iter().map(|p| p.pin.as_str()).collect();
        assert_eq!(names, ["1", "3", "2", "MP"]);
        assert_eq!((p[0].shape.as_str(), p[1].shape.as_str()), ("rect", "circle"));
        // 2 mm from its neighbour: the full ring (0.9 + 0.6); 1.4 mm: 1.4 − 0.9 − 0.4 leaves a 0.15 mm ring
        assert_eq!(p[0].w, 1.5);
        assert_eq!(p[2].w, 1.2);
        assert_eq!((p[3].w, p[3].drill), (2.4, Some(1.8)));
        assert!(summary(&l).contains("1 個に、続きの番号"));
    }
}
