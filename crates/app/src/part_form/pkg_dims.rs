//! A footprint from numbers (候補 Q23): the boxes of the package tab with the letter each number has on the picture, the
//! dimension lines of those numbers on the preview of the part's shape, the distance of two rows given centre to centre, outside
//! or inside, and the packages `PackageSpec` has no kind for: four unlike sides, a BGA, a 2-row surface-mount connector.
//! Those become a list of pads (`PackageSpec::Explicit`).

use super::datasheet_view::Target;
use super::origin::Field;
use super::{PartForm, PkgKind};
use eframe::egui::{self, Align2, Color32, Pos2};
use part_lib::PinDef;
use pcb_core::footprints::Footprint;
use pcb_core::package::{PackageSpec, PadSpec};
use serde::{Deserialize, Serialize};

/// How a drawing gives the distance of two rows of pads. The form keeps the distance of the centres; the boxes show this one.
#[derive(Clone, Copy, PartialEq, Debug, Default, Serialize, Deserialize)]
pub enum ApartBy {
    #[default]
    Centre,
    Outer,
    Inner,
}

impl ApartBy {
    /// What is added to the distance of the centres, in pad lengths.
    fn lengths(self) -> f64 {
        match self {
            ApartBy::Centre => 0.0,
            ApartBy::Outer => 1.0,
            ApartBy::Inner => -1.0,
        }
    }
}

/// The letters of a BGA's rows (JEDEC: no I, O, Q, S, X, Z), then AA, AB...
const ROW_LETTERS: &[u8] = b"ABCDEFGHJKLMNPRTUVWY";

/// The name of the ball in row `r` (0 = the top one) and column `c` (0 = the left one).
pub(super) fn ball_name(r: usize, c: usize) -> String {
    let n = ROW_LETTERS.len();
    let mut s = String::new();
    if r >= n {
        s.push(ROW_LETTERS[(r / n - 1).min(n - 1)] as char);
    }
    s.push(ROW_LETTERS[r % n] as char);
    format!("{s}{}", c + 1)
}

/// The row and column of a ball's name.
pub(super) fn ball_at(name: &str) -> Option<(usize, usize)> {
    let cut = name.find(|c: char| c.is_ascii_digit())?;
    let (letters, number) = name.split_at(cut);
    let at = |b: u8| ROW_LETTERS.iter().position(|l| *l == b.to_ascii_uppercase());
    let r = match letters.as_bytes() {
        [a] => at(*a)?,
        [a, b] => (at(*a)? + 1) * ROW_LETTERS.len() + at(*b)?,
        _ => return None,
    };
    Some((r, number.parse::<usize>().ok()?.checked_sub(1)?))
}

/// The side of the picture a dimension line runs along.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Side {
    Left,
    Right,
    Above,
    Below,
}

/// One dimension on the preview: between two points of the part (mm), its line on `side` in `lane` (0 = next to the part).
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Dim {
    pub target: Target,
    pub text: String,
    pub a: (f64, f64),
    pub b: (f64, f64),
    pub side: Side,
    pub lane: u8,
}

fn rect(pin: &str, x: f64, y: f64, w: f64, h: f64) -> PadSpec {
    PadSpec { pin: pin.into(), x, y, shape: "rect".into(), w, h, r: 0.0, drill: None, slot: 0.0, slot_v: false, poly: vec![] }
}

impl PartForm {
    /// Whether the package has two rows of flat pads, whose distance a drawing gives in one of three ways.
    fn has_apart(&self) -> bool {
        match self.pkg {
            PkgKind::Chip2 | PkgKind::Quad => true,
            PkgKind::Dual => !self.tht,
            PkgKind::Row2 => self.row2_smd,
            _ => false,
        }
    }

    /// Whether `t` is a distance of two rows (shown the way `apart_by` says).
    fn is_apart(&self, t: Target) -> bool {
        self.has_apart() && (matches!(t, Target::Row | Target::Span | Target::SpanY) || (t == Target::Pitch && self.pkg == PkgKind::Chip2))
    }

    fn apart_add(&self) -> f64 {
        self.apart_by.lengths() * self.len
    }

    /// The number a package box shows (mm): the distance of two rows the way it is given, the others as they are kept.
    pub(super) fn field_value(&self, t: Target) -> f64 {
        let v = match t {
            Target::Pitch => self.pitch,
            Target::Row => self.row,
            Target::PadLen => self.len,
            Target::PadWidth => self.width,
            Target::Span => self.span,
            Target::SpanY => self.span_y,
            Target::PadDia => self.pad_d,
            Target::Drill => self.drill,
            Target::BodyW => self.body_w,
            Target::BodyH => self.body_h,
            Target::Height => self.height,
            Target::ThermalW => self.thermal_w,
            Target::ThermalH => self.thermal_h,
            Target::Name | Target::MaxV | Target::MaxI | Target::MaxP => 0.0,
        };
        if self.is_apart(t) { v + self.apart_add() } else { v }
    }

    /// Puts a number into a package box as it is written in the drawing. With the rows given outside or inside, another pad
    /// length leaves those distances and moves the centres.
    pub(super) fn put_field(&mut self, t: Target, v: f64) {
        if t == Target::PadLen && self.has_apart() {
            let moved = self.apart_by.lengths() * (self.len - v);
            self.len = v;
            match self.pkg {
                PkgKind::Chip2 => self.pitch += moved,
                PkgKind::Quad => {
                    self.span += moved;
                    self.span_y += moved;
                }
                _ => self.row += moved,
            }
            return;
        }
        let v = if self.is_apart(t) { v - self.apart_add() } else { v };
        *match t {
            Target::Pitch => &mut self.pitch,
            Target::Row => &mut self.row,
            Target::PadLen => &mut self.len,
            Target::PadWidth => &mut self.width,
            Target::Span => &mut self.span,
            Target::SpanY => &mut self.span_y,
            Target::PadDia => &mut self.pad_d,
            Target::Drill => &mut self.drill,
            Target::BodyW => &mut self.body_w,
            Target::BodyH => &mut self.body_h,
            Target::Height => &mut self.height,
            Target::ThermalW => &mut self.thermal_w,
            Target::ThermalH => &mut self.thermal_h,
            Target::Name | Target::MaxV | Target::MaxI | Target::MaxP => return,
        } = v;
    }

    /// The letter of a dimension on the picture and beside its box (IPC-7351's, as land pattern drawings use them).
    pub(super) fn dim_letter(&self, t: Target) -> &'static str {
        if self.is_apart(t) {
            return match (self.apart_by, t) {
                (ApartBy::Centre, Target::SpanY) => "C2",
                (ApartBy::Outer, Target::SpanY) => "Z2",
                (ApartBy::Inner, Target::SpanY) => "G2",
                (ApartBy::Centre, _) => "C",
                (ApartBy::Outer, _) => "Z",
                (ApartBy::Inner, _) => "G",
            };
        }
        match t {
            Target::Pitch => "E",
            Target::Row | Target::Span => "C",
            Target::PadLen => "Y",
            Target::PadWidth => "X",
            Target::PadDia => "D",
            Target::Drill => "d",
            Target::ThermalW => "X2",
            Target::ThermalH => "Y2",
            Target::BodyW => "W",
            Target::BodyH => "L",
            _ => "",
        }
    }

    /// The pads of the kinds `PackageSpec` has no word for (None = it has one).
    pub(super) fn listed_package(&self, pins: &[PinDef], n: usize) -> Result<Option<PackageSpec>, String> {
        let positive = |name: &str, v: f64| if v > 0.0 { Ok(()) } else { Err(format!("{name}は 0 より大きい値にしてください")) };
        let mut pads = vec![];
        match self.pkg {
            PkgKind::Quad if self.quad_side > 0 => {
                let left = self.quad_side;
                if n % 2 != 0 || n <= 2 * left {
                    return Err(format!("左右の 1 辺に {left} 本ずつでは、{n} 本のピンを上下に同じ数ずつ分けられません。1 辺の本数かピン表を直してください"));
                }
                for (name, v) in [("ピッチ", self.pitch), ("左右のパッドの間隔", self.span), ("上下のパッドの間隔", self.span_y), ("パッド長", self.len), ("パッド幅", self.width)] {
                    positive(name, v)?;
                }
                let low = n / 2 - left;
                let step = |i: usize, of: usize| (i as f64 - (of as f64 - 1.0) / 2.0) * self.pitch;
                let (hx, hy, l, w) = (self.span / 2.0, self.span_y / 2.0, self.len, self.width);
                for k in 0..n {
                    let pin = (k + 1).to_string();
                    pads.push(if k < left {
                        rect(&pin, -hx, -step(k, left), l, w)
                    } else if k < left + low {
                        rect(&pin, step(k - left, low), -hy, w, l)
                    } else if k < 2 * left + low {
                        rect(&pin, hx, step(k - left - low, left), l, w)
                    } else {
                        rect(&pin, -step(k - 2 * left - low, low), hy, w, l)
                    });
                }
            }
            PkgKind::Row2 if self.row2_smd || self.row2_along => {
                if n < 2 || n % 2 != 0 {
                    return Err("2列のコネクタのピン数は偶数にしてください".into());
                }
                positive("ピッチ", self.pitch)?;
                positive("列間隔", self.row)?;
                if self.row2_smd {
                    positive("パッド長", self.len)?;
                    positive("パッド幅", self.width)?;
                } else {
                    positive("穴径", self.drill)?;
                    if self.pad_d <= self.drill {
                        return Err("パッド径は穴径より大きくしてください".into());
                    }
                }
                for k in 0..n {
                    let (col, row) = if self.row2_along { (k / (n / 2), k % (n / 2)) } else { (k % 2, k / 2) };
                    let (x, y) = (col as f64 * self.row, -(row as f64) * self.pitch);
                    let pin = (k + 1).to_string();
                    pads.push(if self.row2_smd {
                        rect(&pin, x, y, self.len, self.width)
                    } else {
                        let shape = if k == 0 { pcb_core::PadShape::tht_round(self.pad_d, self.pad_d) } else { pcb_core::PadShape::Circle { d: self.pad_d } };
                        let (word, w, h, r) = pcb_core::package::shape_words(shape);
                        PadSpec { shape: word.into(), r, drill: Some(self.drill), ..rect(&pin, x, y, w, h) }
                    });
                }
            }
            PkgKind::Grid => {
                positive("ピッチ", self.pitch)?;
                positive("パッド径", self.pad_d)?;
                let extras: Vec<String> = self.parse_extras()?.0.into_iter().map(|p| p.pin).collect();
                for p in pins.iter().filter(|p| !p.sim_only && !extras.contains(&p.number)) {
                    let (r, c) = ball_at(&p.number).ok_or_else(|| format!("BGA の球の番号は「A1」のように行の文字と列の数字で書きます: 「{}」。「球をピン表に並べる」で、番号を入れられます", p.number))?;
                    if r >= self.grid_rows || c >= self.grid_cols {
                        return Err(format!("球 {} が、{} 列 × {} 行の外にあります。列と行の数か、ピン表を直してください", p.number, self.grid_cols, self.grid_rows));
                    }
                    let x = (c as f64 - (self.grid_cols as f64 - 1.0) / 2.0) * self.pitch;
                    let y = ((self.grid_rows as f64 - 1.0) / 2.0 - r as f64) * self.pitch;
                    pads.push(PadSpec { shape: "circle".into(), ..rect(&p.number, x, y, self.pad_d, 0.0) });
                }
            }
            _ => return Ok(None),
        }
        Ok(Some(PackageSpec::Explicit { pads, holes: vec![] }))
    }

    /// 「球をピン表に並べる」: a line for every ball of the grid but the empty middle; a line already there keeps its name.
    pub(super) fn fill_balls(&mut self) {
        let old: std::collections::HashMap<String, String> = self.pins_text.lines().filter_map(|l| Some((l.split_whitespace().next()?.to_string(), l.to_string()))).collect();
        let gap = |i: usize, of: usize, empty: usize| {
            let from = of.saturating_sub(empty) / 2;
            (from..from + empty).contains(&i)
        };
        let mut lines = vec![];
        for r in 0..self.grid_rows {
            for c in 0..self.grid_cols {
                if gap(r, self.grid_rows, self.grid_gap.1) && gap(c, self.grid_cols, self.grid_gap.0) {
                    continue;
                }
                let name = ball_name(r, c);
                lines.push(old.get(&name).cloned().unwrap_or_else(|| format!("{name} {name}")));
            }
        }
        self.pins_text = lines.join("\n");
    }

    /// `--form-pkg KIND`: a package of that kind with an example's numbers and pins.
    pub fn example_package(&mut self, kind: &str) {
        self.fp_preset.clear();
        self.keep_package = false;
        let pins = |n: usize| (1..=n).map(|i| format!("{i} P{i}")).collect::<Vec<_>>().join("\n");
        match kind {
            "bga" => {
                self.set_pkg(PkgKind::Grid);
                (self.grid_cols, self.grid_rows, self.grid_gap, self.pitch, self.pad_d) = (7, 7, (3, 3), 0.8, 0.4);
                self.fill_balls();
            }
            "rect" => {
                self.set_pkg(PkgKind::Quad);
                self.pins_text = pins(21);
                (self.quad_side, self.pitch, self.span, self.span_y, self.len, self.width) = (6, 0.5, 2.8, 3.8, 0.6, 0.25);
                (self.thermal_on, self.thermal_pin, self.thermal_w, self.thermal_h) = (true, "21".into(), 1.6, 2.6);
            }
            "smd2" => {
                self.set_pkg(PkgKind::Row2);
                self.pins_text = pins(10);
                (self.row2_smd, self.pitch, self.row, self.len, self.width) = (true, 1.27, 4.0, 2.0, 0.75);
            }
            _ => self.set_pkg(match kind {
                "quad" => PkgKind::Quad,
                "row2" => PkgKind::Row2,
                "chip" => PkgKind::Chip2,
                _ => PkgKind::Dual,
            }),
        }
        self.body_on = false;
    }

    /// Whether the numbers of the package tab make the pads (not a built-in footprint, pads kept as they were, or the picture).
    pub(super) fn by_numbers(&self) -> bool {
        self.fp_preset.trim().is_empty() && !self.keep_package && self.pad_edit.is_none()
    }

    /// The dimensions of the package's numbers on its footprint.
    pub(super) fn dims_on(&self, fp: &Footprint) -> Vec<Dim> {
        if !self.by_numbers() {
            return vec![];
        }
        let mut out: Vec<Dim> = vec![];
        let extras = self.parse_extras().map_or(0, |e| e.0.len());
        let thermal = self.thermal_on && matches!(self.pkg, PkgKind::Dual | PkgKind::Quad);
        let n = fp.pads.len().saturating_sub(extras + usize::from(thermal));
        let pads = &fp.pads[..n];
        let at = |k: usize| (pads[k].pos.x, pads[k].pos.y);
        let mut put = |target: Target, (a, b): ((f64, f64), (f64, f64)), side: Side, lane: u8| {
            let text = format!("{} {}", self.dim_letter(target), crate::board_editor::pad_dims::mm(self.field_value(target)));
            out.push(Dim { target, text, a, b, side, lane });
        };
        // from one side to the other of what is `w` wide (`h` high) round a point
        let across = |(x, y): (f64, f64), w: f64| ((x - w / 2.0, y), (x + w / 2.0, y));
        let upright = |(x, y): (f64, f64), h: f64| ((x, y - h / 2.0), (x, y + h / 2.0));
        let (w_of, h_of) = (|k: usize| pads[k].shape.size().0, |k: usize| pads[k].shape.size().1);
        // from the left pad of a pair to the right one, the way the distance is given
        let ends = if self.has_apart() { self.apart_add() / 2.0 } else { 0.0 };
        let wide = |l: usize, r: usize| ((at(l).0 - ends, at(l).1), (at(r).0 + ends, at(r).1));
        match self.pkg {
            PkgKind::Chip2 if n == 2 => {
                put(Target::Pitch, wide(0, 1), Side::Below, 0);
                put(Target::PadLen, across(at(0), w_of(0)), Side::Above, 0);
                put(Target::PadWidth, upright(at(1), h_of(1)), Side::Right, 0);
            }
            PkgKind::Dual if n >= 2 => {
                let h = n / 2;
                if h >= 2 {
                    put(Target::Pitch, (at(0), at(1)), Side::Left, 0);
                }
                put(Target::Row, wide(h - 1, h), Side::Below, 0);
                put(Target::PadLen, across(at(0), w_of(0)), Side::Above, 0);
                put(Target::PadWidth, upright(at(n - 1), h_of(n - 1)), Side::Right, 0);
                if self.tht && h >= 2 {
                    put(Target::Drill, upright(at(h), self.drill), Side::Right, 0);
                }
            }
            PkgKind::Quad if n >= 4 => {
                let left = if self.quad_side > 0 { self.quad_side } else { n / 4 };
                let low = (n / 2).saturating_sub(left);
                if low == 0 || 2 * (left + low) != n {
                    return out;
                }
                if left >= 2 {
                    put(Target::Pitch, (at(0), at(1)), Side::Left, 0);
                }
                put(Target::Span, wide(left - 1, left + low), Side::Below, 0);
                put(Target::PadLen, across(at(0), w_of(0)), Side::Above, 0);
                // (with the distance of the top and the bottom on the right, the width has more room on the left, below the pitch)
                let (k, side) = if self.quad_side >= 4 { (left - 1, Side::Left) } else { (2 * left + low - 1, Side::Right) };
                put(Target::PadWidth, upright(at(k), h_of(k)), side, 0);
                if self.quad_side > 0 {
                    let (lo, hi) = (at(left + low - 1), at(2 * left + low));
                    put(Target::SpanY, ((lo.0, lo.1 - ends), (hi.0, hi.1 + ends)), Side::Right, 1);
                }
            }
            PkgKind::Row if n >= 1 => {
                if n >= 2 {
                    put(Target::Pitch, (at(0), at(1)), Side::Left, 0);
                }
                put(Target::PadDia, across(at(0), w_of(0)), Side::Above, 0);
                put(Target::Drill, across(at(n - 1), self.drill), Side::Below, 0);
            }
            PkgKind::Row2 if n >= 2 => {
                // (the pad under pin 1, the bottom pair, the top right pad)
                let (second, bottom, right) = if self.row2_along { (1, (n / 2 - 1, n - 1), n / 2) } else { (2, (n - 2, n - 1), 1) };
                if n >= 4 {
                    put(Target::Pitch, (at(0), at(second)), Side::Left, 0);
                }
                put(Target::Row, wide(bottom.0, bottom.1), Side::Below, 0);
                if self.row2_smd {
                    put(Target::PadLen, across(at(0), w_of(0)), Side::Above, 0);
                    put(Target::PadWidth, upright(at(right), h_of(right)), Side::Right, 0);
                } else {
                    put(Target::PadDia, across(at(0), w_of(0)), Side::Above, 0);
                    put(Target::Drill, upright(at(right), self.drill), Side::Right, 0);
                }
            }
            PkgKind::Grid if n >= 1 => {
                // two neighbours of one column: the leftmost pair there is, from the top
                let same = |a: f64, b: f64| (a - b).abs() < 1e-6;
                let below = |i: usize| (0..n).find(|j| same(at(i).0, at(*j).0) && same(at(i).1 - at(*j).1, self.pitch));
                let by = |a: &(f64, f64), b: &(f64, f64)| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1));
                if let Some((i, j)) = (0..n).filter_map(|i| Some((i, below(i)?))).min_by(|a, b| by(&(at(a.0).0, -at(a.0).1), &(at(b.0).0, -at(b.0).1))) {
                    put(Target::Pitch, (at(i), at(j)), Side::Left, 0);
                }
                if let Some(top) = (0..n).min_by(|a, b| by(&(-at(*a).1, at(*a).0), &(-at(*b).1, at(*b).0))) {
                    put(Target::PadDia, across(at(top), w_of(top)), Side::Above, 0);
                }
            }
            _ => {}
        }
        if thermal {
            put(Target::ThermalW, across((0.0, 0.0), self.thermal_w), Side::Below, 1);
            put(Target::ThermalH, upright((0.0, 0.0), self.thermal_h), Side::Right, 2);
        }
        // the body's only while its box is pointed at: with the pads' the picture would be all lines
        if self.body_on {
            let c = (self.body_x, self.body_y);
            match self.dim_hot {
                Some(Target::BodyW) => put(Target::BodyW, across(c, self.body_w), Side::Above, 1),
                Some(Target::BodyH) => put(Target::BodyH, upright(c, self.body_h), Side::Left, 1),
                _ => {}
            }
        }
        out
    }

    /// The dimensions of the chosen package kind, two to a row: the label, the letter on the picture, the box, where the value came from.
    pub(super) fn pad_dimensions(&mut self, ui: &mut egui::Ui) {
        self.package_counts_ui(ui);
        let targets = self.pad_targets();
        egui::Grid::new("pad_dims").num_columns(4).spacing([8.0, 4.0]).show(ui, |ui| {
            for (i, t) in targets.iter().enumerate() {
                let label = self.dim_label(*t);
                ui.label(i18n::tr(label));
                ui.horizontal(|ui| self.dim_box(ui, *t, 0.0, super::tabs::pkg_tip(label)));
                if i % 2 == 1 || i + 1 == targets.len() {
                    ui.end_row();
                }
            }
        });
        if self.has_apart() {
            ui.horizontal(|ui| {
                crate::icons::help_label(ui, "間隔の測り方", "向かい合うパッドの間隔を、データシートの図がどこからどこまでで書いているか。外側・内側の数字もそのまま入れられます (パッド長から中心の間隔を計算します)。切り替えても、パッドの位置は変わりません");
                let ways = [(ApartBy::Centre, "中心 C", "パッドの中心から中心まで"), (ApartBy::Outer, "外側 Z", "パッドの外の端から外の端まで。図の全体の幅です"), (ApartBy::Inner, "内側 G", "パッドの内の端から内の端まで。パッドの間のすきまです")];
                let bar = crate::widgets::segment_bar(ui, &ways.map(|w| (w.1, None)), ways.iter().position(|w| w.0 == self.apart_by));
                for (k, w) in ways.iter().enumerate() {
                    if bar[k].clone().on_hover_text(i18n::tr(w.2)).clicked() {
                        self.set_apart(w.0);
                    }
                }
            });
        }
        if self.pkg == PkgKind::Dual {
            ui.checkbox(&mut self.tht, i18n::tr("スルーホール(DIP)")).on_hover_text(i18n::tr("足を基板の穴に通す形 (DIP) にします。オフなら面実装 (表面にはんだ付け)"));
        }
    }

    /// The label of a dimension box, as this package calls it.
    fn dim_label(&self, t: Target) -> &'static str {
        match t {
            Target::Pitch if self.pkg == PkgKind::Chip2 => "パッドの間隔",
            Target::Span if self.quad_side > 0 => "左右のパッドの間隔",
            t => t.label(),
        }
    }

    /// One dimension box: its letter on the picture, the number, and the mark of where the number came from. The picture shows
    /// the dimension brighter while the box is pointed at or typed in.
    pub(super) fn dim_box(&mut self, ui: &mut egui::Ui, t: Target, min: f64, tip: &str) {
        let letter = self.dim_letter(t);
        if !letter.is_empty() {
            ui.label(egui::RichText::new(letter).small().monospace().color(crate::board_editor::pad_dims::COL)).on_hover_text(i18n::tr("右の「部品の形」の絵の寸法線に付いている記号です"));
        }
        let mut v = self.field_value(t);
        let dv = egui::DragValue::new(&mut v).speed(0.01).range(min..=100.0);
        // 0 of the height means "not given": say so instead of a height of 0.00 mm, which read like a value
        let dv = if t == Target::Height && self.height == 0.0 { dv.custom_formatter(|_, _| i18n::tr("未入力").to_string()) } else { dv.suffix(" mm") };
        let r = ui.add(dv).on_hover_text(i18n::tr(tip));
        if r.changed() {
            self.put_field(t, v);
            self.by_hand(Field::Of(t));
        }
        if r.hovered() || r.has_focus() || r.dragged() {
            self.dim_hot = Some(t);
        }
        self.origin_mark(ui, Field::Of(t));
    }

    /// What a package has besides its millimetres: the pins of a side, the balls of a grid, the kind of a 2-row connector.
    fn package_counts_ui(&mut self, ui: &mut egui::Ui) {
        let count = |ui: &mut egui::Ui, v: &mut usize, lo: usize, tip: &str| {
            ui.add(egui::DragValue::new(v).speed(0.1).range(lo..=60)).on_hover_text(i18n::tr(tip));
        };
        match self.pkg {
            PkgKind::Quad => {
                ui.horizontal_wrapped(|ui| {
                    let mut unlike = self.quad_side > 0;
                    if ui.checkbox(&mut unlike, i18n::tr("左右と上下で本数や間隔が違う (長方形)")).on_hover_text(i18n::tr("長方形の QFN・LQFP のように、左右の辺と上下の辺でピンの数か間隔が違うときに付けます。左右の 1 辺の本数を入れると、残りが上下に分かれます")).changed() {
                        self.quad_side = if unlike { (self.pins_text.lines().filter(|l| !l.trim().is_empty()).count() / 4).max(1) } else { 0 };
                        if self.span_y <= 0.0 {
                            self.span_y = self.span;
                        }
                    }
                    if unlike && self.quad_side > 0 {
                        ui.label(i18n::tr("左右の 1 辺の本数"));
                        count(ui, &mut self.quad_side, 1, "左の辺のピンの数 (右の辺も同じ数)。残りのピンが、上と下の辺に同じ数ずつ並びます");
                    }
                });
            }
            PkgKind::Row2 => {
                ui.horizontal_wrapped(|ui| {
                    ui.checkbox(&mut self.row2_smd, i18n::tr("面実装")).on_hover_text(i18n::tr("足を穴に通さず、表面にはんだ付けする 2 列のコネクタ (基板対基板など) にします。パッドの長さと幅の欄が出ます"));
                    ui.checkbox(&mut self.row2_along, i18n::tr("番号は列ごと (片方の列を数えてから次の列)")).on_hover_text(i18n::tr("オフ: 番号が列をまたぐ並び (1 2 / 3 4 / …。ピンヘッダ・ボックスヘッダ)。オン: 片方の列を上から下へ数え、次の列も上から下へ続ける並び"));
                });
            }
            PkgKind::Grid => {
                ui.horizontal_wrapped(|ui| {
                    ui.label(i18n::tr("列 × 行"));
                    count(ui, &mut self.grid_cols, 1, "横に並ぶ球の数 (1・2・3… と数える向き)");
                    ui.label("×");
                    count(ui, &mut self.grid_rows, 1, "縦に並ぶ球の数 (A・B・C… と数える向き)");
                    ui.label(i18n::tr("中央の空き"));
                    count(ui, &mut self.grid_gap.0, 0, "中央の、球の無い所の列の数 (0 なら全部の球がある)");
                    ui.label("×");
                    count(ui, &mut self.grid_gap.1, 0, "中央の、球の無い所の行の数 (0 なら全部の球がある)");
                    if ui.button(i18n::tr("球をピン表に並べる")).on_hover_text(i18n::tr("A1・A2… の番号の行を、ピン表に入れます (I・O・Q・S・X・Z の文字は使いません)。もうある球の名前は残し、球ではない行は消します。ほかに無い球があれば、ピン表でその行を消してください")).clicked() {
                        self.fill_balls();
                    }
                });
            }
            _ => {}
        }
    }
}

/// Draws the dimensions round the part, `bounds` being the part on the screen; `hot` is the one whose box is pointed at.
pub(super) fn draw_dims(painter: &egui::Painter, dims: &[Dim], hot: Option<Target>, bounds: egui::Rect, to: &dyn Fn(f64, f64) -> Pos2) {
    use crate::board_editor::pad_dims::{COL, dim_line_in, text_in};
    // the one pointed at last, over the others
    let (over, under): (Vec<&Dim>, Vec<&Dim>) = dims.iter().partition(|d| Some(d.target) == hot);
    for d in under.into_iter().chain(over) {
        let col = if Some(d.target) == hot { Color32::from_rgb(255, 214, 90) } else { COL };
        let thin = egui::Stroke::new(1.0, col.gamma_multiply(0.7));
        let off = 12.0 + 18.0 * f32::from(d.lane);
        let (a, b) = (to(d.a.0, d.a.1), to(d.b.0, d.b.1));
        match d.side {
            Side::Above | Side::Below => {
                let up = if d.side == Side::Above { -1.0 } else { 1.0 };
                let y = if d.side == Side::Above { bounds.top() } else { bounds.bottom() } + up * off;
                for e in [a, b] {
                    painter.line_segment([e, Pos2::new(e.x, y + up * 4.0)], thin);
                }
                dim_line_in(painter, Pos2::new(a.x.min(b.x), y), Pos2::new(a.x.max(b.x), y), col);
                let align = if d.side == Side::Above { Align2::CENTER_BOTTOM } else { Align2::CENTER_TOP };
                text_in(painter, Pos2::new((a.x + b.x) / 2.0, y + up * 3.0), align, &d.text, 0.0, col);
            }
            Side::Left | Side::Right => {
                let out = if d.side == Side::Left { -1.0 } else { 1.0 };
                let x = if d.side == Side::Left { bounds.left() } else { bounds.right() } + out * off;
                for e in [a, b] {
                    painter.line_segment([e, Pos2::new(x + out * 4.0, e.y)], thin);
                }
                dim_line_in(painter, Pos2::new(x, a.y.min(b.y)), Pos2::new(x, a.y.max(b.y)), col);
                let align = if d.side == Side::Left { Align2::CENTER_BOTTOM } else { Align2::CENTER_TOP };
                text_in(painter, Pos2::new(x + out * 3.0, (a.y + b.y) / 2.0), align, &d.text, -std::f32::consts::FRAC_PI_2, col);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn form(pkg: PkgKind, pins: usize) -> PartForm {
        let mut f = PartForm { name: "X".into(), pins_text: (1..=pins).map(|i| format!("{i} P{i}")).collect::<Vec<_>>().join("\n"), ..Default::default() };
        f.set_pkg(pkg);
        f
    }

    fn built(f: &PartForm) -> Footprint {
        f.to_def().unwrap().footprint().unwrap()
    }

    fn pos(fp: &Footprint, pin: &str) -> (f64, f64) {
        let p = fp.pads.iter().find(|p| p.pin == pin).unwrap();
        ((p.pos.x * 1e6).round() / 1e6, (p.pos.y * 1e6).round() / 1e6)
    }

    /// How many dimensions are drawn, each as long as the number its box shows: the picture cannot say another thing than the boxes.
    fn drawn_as_typed(f: &PartForm) -> usize {
        let dims = f.dims_on(&built(f));
        for d in &dims {
            let long = match d.side {
                Side::Above | Side::Below => (d.a.0 - d.b.0).abs(),
                Side::Left | Side::Right => (d.a.1 - d.b.1).abs(),
            };
            assert!((long - f.field_value(d.target)).abs() < 1e-9, "{:?}: drawn {long}, typed {}", d.target, f.field_value(d.target));
        }
        dims.len()
    }

    #[test]
    fn balls_are_named_as_jedec_does() {
        assert_eq!([ball_name(0, 0), ball_name(8, 1), ball_name(19, 0), ball_name(20, 3)], ["A1", "J2", "Y1", "AA4"]);
        for (r, c) in [(0, 0), (8, 1), (19, 9), (20, 3), (41, 0)] {
            assert_eq!(ball_at(&ball_name(r, c)), Some((r, c)));
        }
        assert_eq!((ball_at("7"), ball_at("I1"), ball_at("A0"), ball_at("A")), (None, None, None, None));
    }

    #[test]
    fn a_bga_from_its_numbers() {
        let mut f = form(PkgKind::Grid, 8);
        assert!(f.to_def().is_err(), "the numbers 1-8 are no balls");
        (f.grid_cols, f.grid_rows, f.grid_gap, f.pitch, f.pad_d) = (5, 4, (1, 2), 0.8, 0.4);
        f.fill_balls();
        let fp = built(&f);
        assert_eq!(fp.pads.len(), 5 * 4 - 2);
        assert_eq!((pos(&fp, "A1"), pos(&fp, "D5")), ((-1.6, 1.2), (1.6, -1.2)));
        assert!(!fp.pads.iter().any(|p| p.pin == "B3" || p.pin == "C3") && fp.pads.iter().all(|p| p.drill.is_none()));
        assert_eq!(drawn_as_typed(&f), 2);
        // a name typed stays when the grid is filled in again
        f.pins_text = f.pins_text.replace("A1 A1", "A1 VDD");
        f.grid_cols = 6;
        f.fill_balls();
        assert!(f.pins_text.starts_with("A1 VDD\n") && f.pins_text.contains("A6 A6"));
        f.grid_cols = 3;
        assert!(f.to_def().unwrap_err().contains("外にあります"));
    }

    #[test]
    fn four_unlike_sides() {
        let mut f = form(PkgKind::Quad, 20);
        (f.quad_side, f.pitch, f.span, f.span_y, f.len, f.width) = (6, 0.5, 2.8, 3.8, 0.6, 0.25);
        let fp = built(&f);
        // 6 down the left, 4 along the bottom, 6 up the right, 4 back along the top
        assert_eq!((pos(&fp, "1"), pos(&fp, "6")), ((-1.4, 1.25), (-1.4, -1.25)));
        assert_eq!((pos(&fp, "7"), pos(&fp, "10")), ((-0.75, -1.9), (0.75, -1.9)));
        assert_eq!((pos(&fp, "11"), pos(&fp, "17"), pos(&fp, "20")), ((1.4, -1.25), (0.75, 1.9), (-0.75, 1.9)));
        assert_eq!(drawn_as_typed(&f), 5);
        f.quad_side = 10;
        assert!(f.to_def().is_err(), "no pins left for the top and the bottom");
        // with equal sides it is the plain quad, pad for pad
        let mut plain = form(PkgKind::Quad, 16);
        let a = built(&plain);
        (plain.quad_side, plain.span_y) = (4, plain.span);
        let b = built(&plain);
        for p in &a.pads {
            assert_eq!(pos(&a, &p.pin), pos(&b, &p.pin));
        }
    }

    #[test]
    fn a_two_row_connector_both_ways() {
        let mut f = form(PkgKind::Row2, 6);
        let header = built(&f);
        assert_eq!(drawn_as_typed(&f), 4);
        (f.row2_along, f.pitch, f.row) = (true, 2.0, 2.0);
        let along = built(&f);
        assert_eq!((pos(&along, "3"), pos(&along, "4"), pos(&along, "6")), ((0.0, -4.0), (2.0, 0.0), (2.0, -4.0)));
        assert!(along.pads.iter().zip(&header.pads).all(|(a, h)| a.shape == h.shape && a.drill == h.drill), "the same pads, pin 1 marked too");
        assert_eq!(drawn_as_typed(&f), 4);
        (f.row2_smd, f.row2_along, f.len, f.width) = (true, false, 1.5, 0.3);
        let smd = built(&f);
        assert!(smd.pads.iter().all(|p| p.drill.is_none() && p.shape.size() == (1.5, 0.3)));
        assert_eq!((pos(&smd, "2"), pos(&smd, "3")), ((2.0, 0.0), (0.0, -2.0)));
        assert_eq!(drawn_as_typed(&f), 4);
    }

    #[test]
    fn rows_given_outside_or_inside() {
        let mut f = form(PkgKind::Dual, 8);
        (f.tht, f.pitch, f.row, f.len, f.width) = (false, 1.27, 5.4, 1.5, 0.6);
        let before = built(&f);
        for by in [ApartBy::Outer, ApartBy::Inner, ApartBy::Centre] {
            f.apart_by = by;
            assert_eq!(pos(&built(&f), "8"), pos(&before, "8"), "another way to say the same place");
            assert_eq!(drawn_as_typed(&f), 4);
        }
        // the sheet's outside distance, then the pad length: the outside stays where the sheet has it
        f.apart_by = ApartBy::Outer;
        f.put_field(Target::Row, 7.0);
        f.put_field(Target::PadLen, 2.0);
        assert!((f.field_value(Target::Row) - 7.0).abs() < 1e-9 && (f.row - 5.0).abs() < 1e-9);
        assert_eq!(drawn_as_typed(&f), 4);
        // and the two pads of a chip
        let mut c = form(PkgKind::Chip2, 2);
        c.apart_by = ApartBy::Inner;
        c.put_field(Target::Pitch, 0.8);
        c.put_field(Target::PadLen, 1.0);
        assert!((c.pitch - 1.8).abs() < 1e-9);
        assert_eq!(drawn_as_typed(&c), 3);
    }

    #[test]
    fn the_holes_and_the_thermal_pad_have_their_lines() {
        let mut f = form(PkgKind::Dual, 8);
        f.tht = true;
        assert_eq!(drawn_as_typed(&f), 5);
        assert_eq!(drawn_as_typed(&form(PkgKind::Row, 3)), 3);
        let mut q = form(PkgKind::Quad, 17);
        (q.thermal_on, q.thermal_pin) = (true, "17".into());
        assert_eq!(drawn_as_typed(&q), 6);
        // a built-in footprint does not come from the form's numbers
        q.fp_preset = pcb_core::footprints::names().remove(0);
        assert!(!q.by_numbers());
    }
}
