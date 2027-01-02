//! Parts of a hand-built board (stripboard, perfboard) that run into each other, by the shapes of the 3D view
//! (`part_lib::hand_board::hand_clashes`): told in the panel and drawn purple on the board and in the 3D window.

use super::*;
pub(super) use part_lib::hand_board::hand_clashes as strip_clashes;
use pcb_core::body_clash::BodyClash;
use sch_core::stripboard::{At, StripLayout};

/// The way to move a part as a word, seen from the parts' side (`way`: x to the right, y up).
fn way_word(way: (f64, f64)) -> &'static str {
    const WORDS: [&str; 8] = ["右", "右上", "上", "左上", "左", "左下", "下", "右下"];
    WORDS[(way.1.atan2(way.0) / std::f64::consts::FRAC_PI_4).round().rem_euclid(8.0) as usize]
}

/// How many holes to move by for `mm` in the direction (a diagonal step is longer).
fn holes_to_move(c: &BodyClash) -> u32 {
    let step = 2.54 * if way_word(c.way).chars().count() == 2 { std::f64::consts::SQRT_2 } else { 1.0 };
    (c.move_by / step).ceil().max(1.0) as u32
}

impl BreadboardView {
    /// The parts that run into each other, a line each; a click picks the one to move.
    pub(super) fn clash_ui(&mut self, ui: &mut egui::Ui, clashes: &[BodyClash]) {
        for c in clashes {
            let text = i18n::trf!("▲ {} と {} がぶつかります: {} を{}へ {} 穴", c.a, c.b, c.b, i18n::tr_dyn(way_word(c.way)), holes_to_move(c));
            let (low, high) = ((c.z.0 - pcb_core::model3d::BOARD_THICKNESS).max(0.0), (c.z.1 - pcb_core::model3d::BOARD_THICKNESS).max(0.0));
            let tip = i18n::trf!(
                "立体の形で比べると、基板の面から {:.0}〜{:.0} mm の高さで本体や足が同じ場所を取り合っていて、{:.1} mm 離すと当たらなくなります (向きは表から見て)。足の穴の間を変える・回すのも手です。大きさの分からない部品は、よくある大きさで見ています。傾ければ入る 1.2 mm までの重なりは出しません。クリックで動かす部品を選びます。",
                low,
                high,
                c.move_by
            );
            if ui.add(egui::Label::new(egui::RichText::new(text).color(crate::theme::warn())).sense(egui::Sense::click())).on_hover_text(tip).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                self.picked = Some(c.b.clone());
            }
        }
    }
}

/// A purple frame round each part that runs into another.
pub(super) fn draw_clashes(painter: &egui::Painter, l: &StripLayout, clashes: &[BodyClash], to: impl Fn(At) -> Pos2, pitch: f32) {
    let mark = { let [r, g, b] = crate::board_editor::CLASH; Color32::from_rgb(r, g, b) };
    for p in l.parts.iter().filter(|p| clashes.iter().any(|c| c.a == p.refdes || c.b == p.refdes)) {
        let pts: Vec<Pos2> = p.leads.iter().map(|(_, a)| to(*a)).collect();
        let r = Rect::from_points(&pts).expand(pitch * 0.7);
        let c = [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom(), r.left_top()];
        painter.extend(egui::Shape::dashed_line(&c, Stroke::new(2.0, mark), pitch * 0.4, pitch * 0.25));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sch_core::stripboard::StripPart;
    use sch_core::mount::Mount;
    use sch_core::{Kind, Schematic};

    fn two(refdes: &str, a: At, b: At, pins: [&str; 2]) -> StripPart {
        StripPart { refdes: refdes.into(), look: sch_core::breadboard::Look::TwoLead, leads: vec![(pins[0].into(), a), (pins[1].into(), b)], mount: Mount::Leaded }
    }

    /// Two 5 mm LEDs a hole apart are told, with the way to move and how far; three holes apart they are not, nor two resistors
    /// lying side by side (2.4 mm wide, a hole apart).
    #[test]
    fn leds_too_near_are_told_and_resistors_side_by_side_are_not() {
        let mut sch = Schematic::default();
        for (r, k) in [("D1", Kind::Led), ("D2", Kind::Led), ("R1", Kind::Resistor), ("R2", Kind::Resistor)] {
            let i = sch.add(k, (0, 0), 0);
            (sch.components[i].refdes, sch.components[i].value) = (r.into(), "1k".into());
        }
        let layout = |col: u16| StripLayout {
            rows: 20,
            cols: 20,
            perf: true,
            parts: vec![two("D1", (2, 2), (3, 2), ["A", "K"]), two("D2", (2, col), (3, col), ["A", "K"]), two("R1", (10, 2), (10, 6), ["1", "2"]), two("R2", (11, 2), (11, 6), ["1", "2"])],
            ..Default::default()
        };
        let found = strip_clashes(&layout(3), &sch, &[]);
        assert_eq!(found.len(), 1, "{found:?}");
        let c = &found[0];
        assert_eq!((c.a.as_str(), c.b.as_str(), way_word(c.way), holes_to_move(c)), ("D1", "D2", "右", 2), "{c:?}");
        assert!(strip_clashes(&layout(5), &sch, &[]).is_empty());
    }

    #[test]
    fn the_way_is_named() {
        assert_eq!([(1.0, 0.0), (0.0, 1.0), (-1.0, 0.05), (0.7, -0.7), (0.9, -0.05)].map(way_word), ["右", "上", "左", "右下", "右"]);
    }

    /// The automatic layouts keep the bodies apart: rows of LEDs, fuses and big electrolytics that stood in each other when only
    /// their holes were looked at, with every part on the board and every net joined.
    #[test]
    fn the_automatic_layouts_keep_the_bodies_apart() {
        for name in ["segment_basics", "fuse_basics", "cap_impedance", "battery_bar_lm3914"] {
            let mut ed = SchEditor::default();
            ed.load_path(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../docs/examples/{name}.schjson")));
            let (rooms, opt) = (part_lib::hand_board::hand_rooms(&ed.sch, ed.library.clone()), Default::default());
            let strip = sch_core::stripboard::strip_layout_with(&ed.sch, opt);
            for l in [sch_core::perfboard::perf_layout_in(&ed.sch, opt, &rooms), sch_core::stripboard::strip_layout_in(&ed.sch, opt, &rooms)] {
                let c = strip_clashes(&l, &ed.sch, &ed.library);
                assert!(c.is_empty(), "{name} perf {}: {c:?}", l.perf);
                assert_eq!(l.parts.len(), strip.parts.len(), "{name}: every part on the board");
                assert!(sch_core::stripboard::strip_unjoined(&ed.sch, &l).is_empty() && sch_core::stripboard::strip_check(&ed.sch, &l).is_empty(), "{name}");
            }
        }
    }

    /// How many parts run into each other in the automatic layouts of the samples (`--ignored --nocapture`), and how long it takes.
    #[test]
    #[ignore]
    fn clashes_in_the_samples() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
        let mut files: Vec<_> = std::fs::read_dir(dir).unwrap().filter_map(|e| Some(e.ok()?.path())).filter(|p| p.extension().is_some_and(|x| x == "schjson")).collect();
        files.sort();
        let next = std::sync::atomic::AtomicUsize::new(0);
        std::thread::scope(|s| {
            for _ in 0..4 {
                s.spawn(|| {
                    while let Some(f) = files.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
                        let mut ed = SchEditor::default();
                        ed.load_path(f.clone());
                        if ed.sch.components.len() > 40 {
                            continue;
                        }
                        for perf in [true, false] {
                            let opt = sch_core::stripboard::StripOptions::for_board(None, None, false);
                            let t = std::time::Instant::now();
                            let rooms = part_lib::hand_board::hand_rooms(&ed.sch, ed.library.clone());
                            let l = if perf { sch_core::perfboard::perf_layout_in(&ed.sch, opt, &rooms) } else { sch_core::stripboard::strip_layout_in(&ed.sch, opt, &rooms) };
                            let ms = t.elapsed().as_secs_f64() * 1e3;
                            let c = strip_clashes(&l, &ed.sch, &ed.library);
                            let what: Vec<String> = c.iter().map(|c| format!("{}-{} {:.1} z{:.0}-{:.0}", c.a, c.b, c.move_by, c.z.0, c.z.1)).collect();
                            let apart = sch_core::stripboard::strip_unjoined(&ed.sch, &l).len();
                            println!("@{}\t{}\tparts={}\tclash={}\tapart={apart}\tlinks={}\tholes={}\tms={ms:.0}\t{}", f.file_stem().unwrap().to_string_lossy(), if perf { "perf" } else { "strip" }, l.parts.len(), c.len(), l.links.len(), l.rows as u32 * l.cols as u32, what.join(", "));
                        }
                    }
                });
            }
        });
    }
}
