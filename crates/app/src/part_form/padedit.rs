//! "絵で直す": the pads of the part as a list the learner edits on a picture of the footprint, in the "④ 部品の形" tab. Click a
//! pad to pick it (Shift adds to the picked ones, a drag on an empty spot picks all inside its box), drag it (or the arrow keys)
//! to move it on a grid, line the picked pads up or space them evenly, change their shape and size in the boxes below, add a pad
//! next to it or take it away. The holes without plating are picked and moved the same way, and the silkscreen gets lines and
//! closed shapes drawn by hand (`part_lib::SilkShape`: rectangles, circles, polygons) whose corners are edited the way a pour's are
//! (`board_editor/zoneedit.rs`, on the same `pcb_core::shape::Shape`). A pad can be a polygon too ("poly": drawn corner by corner, or
//! made from a rectangle or a circle), with its corners edited the same way (`Piece`): drag a corner or an arc's middle, double click a side to put a
//! corner there, Delete a corner, right click to make a side an arc or straight. The picture writes the dimensions of what is picked
//! (`pcb_core::dimension::Dimension`: the pitch between pads, a pad's size, a silk shape's size, a hole's place). Ctrl+Z goes back. While this is on, the pads are this list
//! (`PackageSpec::Explicit`) and the dimension boxes of the tab are not used.

use super::*;
use part_lib::SilkShape;
use pcb_core::dimension::{DimDir, Dimension};
use pcb_core::polypad::{anchor, PolyPad};
use pcb_core::shape::Shape;
use pcb_core::Point;

/// The grids a pad snaps to while it is dragged or moved with the arrow keys, in mm.
pub(super) const SNAPS: &[f64] = &[0.01, 0.05, 0.1, 0.25, 0.635, 1.27];

/// The shapes offered, as the words of a `PadSpec` and their labels.
const SHAPES: &[(&str, &str, &str)] = &[
    ("roundrect", "角丸", "角を丸めた四角。面実装のパッドのふつうの形 (角の半径は短い辺の 25% が既定)"),
    ("rect", "四角", "四角。基板では、面実装は角丸と同じ既定の丸み、穴のあるパッドは角を 0.1 mm だけ丸めます (1 番ピンの印に)"),
    ("oval", "長円", "両端が丸い形。リード部品の穴のパッドに"),
    ("circle", "円", "丸いパッド。幅が直径です"),
    ("poly", "多角形", "角と円弧で自由に描いた形 (放熱パッドの切り欠きや、4 端子の抵抗のランドに)。いまの形の角から始めて、絵の上で直します。穴のないパッドだけに使えます"),
];

/// What a drag on the picture does.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PadTool {
    /// Pick and move pads, holes and silk lines, and edit a silk shape's corners.
    #[default]
    Select,
    SilkLine,
    SilkRect,
    SilkCircle,
    /// Click the corners one by one; a double click (or a click on the first corner, or Enter) closes the shape.
    SilkPoly,
    /// The same, closing into a pad.
    PadPoly,
}

impl PadTool {
    /// The tools that draw corner by corner.
    fn by_corners(self) -> bool {
        matches!(self, PadTool::SilkPoly | PadTool::PadPoly)
    }
}

/// What has corners to edit: a silk piece, or a polygon pad (indices into `silk` and `pads`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Piece {
    Silk(usize),
    Pad(usize),
}

/// A corner of a picked piece, or the point its arc from that corner passes through: (piece, corner, the arc's middle).
/// A line's two ends are corners 0 and 1.
pub type Handle = (Piece, usize, bool);

/// The outline of a polygon pad where it is on the footprint; `None` for the other shapes.
fn pad_outline(p: &PadSpec) -> Option<Shape> {
    (p.shape == "poly").then(|| Shape { verts: p.poly.clone() }.moved(Point::new(p.x, p.y)))
}

/// Gives a polygon pad the outline `s` (where it is on the footprint). Its position (where tracks end) stays while it is well inside
/// the copper, or while the sides cross (drawn on the way to something else); otherwise it goes to the middle of the widest part.
fn set_pad_outline(p: &mut PadSpec, s: &Shape) {
    let r6 = |v: f64| (v * 1e6).round() / 1e6;
    let from = |at: Point| {
        let m = s.moved(Point::new(-at.x, -at.y));
        Shape { verts: m.verts.into_iter().map(|v| pcb_core::shape::Vertex { p: Point::new(r6(v.p.x), r6(v.p.y)), arc_mid: v.arc_mid.map(|q| Point::new(r6(q.x), r6(q.y))) }).collect() }
    };
    let good = |at: Point| PolyPad::new(&from(at)).is_ok_and(|o| o.distance(Point::default()) <= -0.05);
    let mut at = Point::new(p.x, p.y);
    if !good(at)
        && let Some(a) = anchor(s)
        && PolyPad::new(&from(a)).is_ok()
    {
        // on round numbers where that is in the copper too
        at = [0.05, 0.01, 0.001].iter().map(|g| Point::new(snap(a.x, *g), snap(a.y, *g))).find(|q| good(*q)).unwrap_or(a);
    }
    (p.x, p.y, p.poly) = (at.x, at.y, from(at).verts);
    if let Some((lo, hi)) = s.bounds() {
        (p.w, p.h) = (r6(hi.x - lo.x), r6(hi.y - lo.y));
    }
}

/// The box round a pad's copper on the footprint: (x0, y0, x1, y1) mm.
fn pad_box(p: &PadSpec) -> (f64, f64, f64, f64) {
    if let Some((lo, hi)) = pad_outline(p).and_then(|s| s.bounds()) {
        let r6 = |v: f64| (v * 1e6).round() / 1e6;
        return (r6(lo.x), r6(lo.y), r6(hi.x), r6(hi.y));
    }
    let (w, h) = p.pad_shape().map(|s| s.size()).unwrap_or((p.w, p.h));
    (p.x - w / 2.0, p.y - h / 2.0, p.x + w / 2.0, p.y + h / 2.0)
}

/// Changes a pad to the shape `key` (a word of `SHAPES`): to a polygon with the corners and arcs of the shape it has; from one to
/// the box round it.
fn set_pad_shape(p: &mut PadSpec, key: &str) {
    if key == p.shape || key == "poly" && p.drill.is_some() {
        return;
    }
    if key == "poly" {
        let (x0, y0, x1, y1) = pad_box(p);
        let r = match (p.shape.as_str(), p.pad_shape()) {
            // (a plain rectangle: its four corners, without the small rounding the board gives it)
            ("rect", _) | (_, Err(_)) => 0.0,
            (_, Ok(s)) => s.corner_radius(),
        };
        let s = if p.shape == "circle" { Shape::circle(Point::new(p.x, p.y), (x1 - x0) / 2.0) } else { Shape::rect(x0, y0, x1, y1, r) };
        p.shape = "poly".into();
        set_pad_outline(p, &s);
        return;
    }
    if p.shape == "poly" {
        let r6 = |v: f64| (v * 1e6).round() / 1e6;
        let (x0, y0, x1, y1) = pad_box(p);
        (p.x, p.y, p.w, p.h) = (r6((x0 + x1) / 2.0), r6((y0 + y1) / 2.0), r6(x1 - x0), r6(y1 - y0));
        p.poly.clear();
    }
    p.shape = key.into();
}

/// How the picked pads are lined up (`PadEdit::align`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    Left,
    Right,
    Top,
    Bottom,
    CenterX,
    CenterY,
    /// The same step between them, left to right (the two at the ends stay).
    SpreadX,
    /// The same step between them, bottom to top.
    SpreadY,
}

/// The buttons of `Align`: the way, its label and what it does.
const ALIGNS: &[(Align, &str, &str)] = &[
    (Align::Left, "左揃え", "選んだパッドの中心を、いちばん左のパッドの X に揃えます"),
    (Align::Right, "右揃え", "選んだパッドの中心を、いちばん右のパッドの X に揃えます"),
    (Align::Top, "上揃え", "選んだパッドの中心を、いちばん上のパッドの Y に揃えます"),
    (Align::Bottom, "下揃え", "選んだパッドの中心を、いちばん下のパッドの Y に揃えます"),
    (Align::CenterX, "縦の中心", "選んだパッドの中心を、左右の真ん中の X に揃えます (縦に 1 列に並びます)"),
    (Align::CenterY, "横の中心", "選んだパッドの中心を、上下の真ん中の Y に揃えます (横に 1 列に並びます)"),
    (Align::SpreadX, "横に等間隔", "左右の端のパッドはそのままで、間のパッドを同じ間隔に並べます"),
    (Align::SpreadY, "縦に等間隔", "上下の端のパッドはそのままで、間のパッドを同じ間隔に並べます"),
];

/// Everything one undo step puts back.
type State = (Vec<PadSpec>, Vec<HoleSpec>, Vec<SilkShape>);

#[derive(Clone, Debug, PartialEq)]
pub struct PadEdit {
    pub pads: Vec<PadSpec>,
    pub holes: Vec<HoleSpec>,
    /// The silkscreen drawn by hand (mm, +y up).
    pub silk: Vec<SilkShape>,
    /// The pad picked (an index into `pads`): the one whose boxes are shown.
    pub sel: Option<usize>,
    /// More pads picked with it (Shift, or the box of a drag), for moving and lining up together.
    pub multi: Vec<usize>,
    /// The hole without plating picked (an index into `holes`).
    pub hole: Option<usize>,
    /// The silk line or circle picked (an index into `silk`).
    pub silk_sel: Option<usize>,
    pub tool: PadTool,
    /// The corner of the picked piece picked (`Handle`), and whether it is being dragged.
    pub vsel: Option<Handle>,
    vdrag: bool,
    /// Where the pad was when the drag of its corner began: it stays there as long as the outline allows it, whatever the outline
    /// was on the way.
    home: Option<(f64, f64)>,
    /// The corners of a polygon being drawn (`PadTool::SilkPoly`, `PadTool::PadPoly`).
    pub poly: Vec<(f64, f64)>,
    /// Write the dimensions of what is picked on the picture.
    pub dims: bool,
    /// Write how far what is picked is from the part's centre (the origin), across and up.
    pub from_origin: bool,
    /// Where the right click landed (mm), for the menu of a silk shape's side or corner.
    menu_at: Option<(f64, f64)>,
    /// The grid in mm (one of `SNAPS`).
    pub snap: f64,
    /// Earlier states, the last one on top.
    undo: Vec<State>,
    /// While something is dragged: where it was grabbed (mm from the point it moves by) and the view kept still meanwhile.
    drag: Option<(f64, f64)>,
    frozen: Option<View>,
    /// While a box is dragged on an empty spot (picks the pads inside), or a silk piece is drawn: its two corners in mm.
    band: Option<((f64, f64), (f64, f64))>,
    /// The canvas as the wheel and the middle button left it; None: the whole footprint, fitted.
    view: Option<View>,
    /// Where the picture was drawn last and how (the tests point at a pad with it).
    shown: Option<(Rect, View)>,
}

/// Which part of the footprint the picture shows: the middle and the pixels per mm.
#[derive(Clone, Copy, Debug, PartialEq)]
struct View {
    cx: f64,
    cy: f64,
    scale: f32,
}

/// `v` on the grid of `step` mm (rounded off past 1e-6 so 0.1 + 0.05 shows as 0.15).
pub(super) fn snap(v: f64, step: f64) -> f64 {
    if step <= 0.0 {
        return v;
    }
    ((v / step).round() * step * 1e6).round() / 1e6
}

/// The next free pin number: one past the highest number used (or "1"); names that are not numbers are skipped.
pub(super) fn next_pin(pads: &[PadSpec]) -> String {
    (pads.iter().filter_map(|p| p.pin.trim().parse::<u32>().ok()).max().unwrap_or(0) + 1).to_string()
}

/// How far (mm) the point is from a silk piece's line.
fn silk_distance(s: &SilkShape, x: f64, y: f64) -> f64 {
    match s {
        SilkShape::Shape { shape } => shape.nearest_edge(Point::new(x, y)).map_or(f64::MAX, |(_, _, d)| d),
        SilkShape::Line { a, b } => {
            let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
            let len2 = dx * dx + dy * dy;
            let t = if len2 > 0.0 { (((x - a[0]) * dx + (y - a[1]) * dy) / len2).clamp(0.0, 1.0) } else { 0.0 };
            (x - a[0] - t * dx).hypot(y - a[1] - t * dy)
        }
    }
}

/// The point a silk piece is dragged by (a line's first end, a shape's first corner).
fn silk_anchor(s: &SilkShape) -> (f64, f64) {
    match s {
        SilkShape::Line { a, .. } => (a[0], a[1]),
        SilkShape::Shape { shape } => shape.verts.first().map_or((0.0, 0.0), |v| (v.p.x, v.p.y)),
    }
}

/// The points of a silk piece to draw: a line's two ends, a shape's corners and the points along its arcs, closed.
fn silk_points(s: &SilkShape) -> Vec<(f64, f64)> {
    match s {
        SilkShape::Line { a, b } => vec![(a[0], a[1]), (b[0], b[1])],
        SilkShape::Shape { shape } => {
            let mut v: Vec<(f64, f64)> = shape.flatten().iter().map(|p| (p.x, p.y)).collect();
            if let Some(f) = v.first().copied() {
                v.push(f);
            }
            v
        }
    }
}

fn silk_shift(s: &mut SilkShape, dx: f64, dy: f64) {
    let r6 = |v: f64| (v * 1e6).round() / 1e6;
    match s {
        SilkShape::Line { a, b } => {
            *a = [r6(a[0] + dx), r6(a[1] + dy)];
            *b = [r6(b[0] + dx), r6(b[1] + dy)];
        }
        SilkShape::Shape { shape } => {
            let m = shape.moved(Point::new(dx, dy));
            *shape = Shape { verts: m.verts.into_iter().map(|v| pcb_core::shape::Vertex { p: Point::new(r6(v.p.x), r6(v.p.y)), arc_mid: v.arc_mid.map(|q| Point::new(r6(q.x), r6(q.y))) }).collect() };
        }
    }
}

impl PadEdit {
    /// The pads of a package as a list to edit.
    pub fn from_package(pkg: &PackageSpec, name: &str) -> Result<PadEdit, String> {
        let fp = pkg.build(name)?;
        let pads = fp.pads.iter().map(|p| parse::pad_spec(&fp, p)).collect();
        let holes = fp.holes.iter().map(|h| HoleSpec { x: h.pos.x, y: h.pos.y, drill: h.drill, slot: h.slot, slot_v: h.slot_v }).collect();
        Ok(PadEdit { pads, holes, silk: vec![], sel: None, multi: vec![], hole: None, silk_sel: None, tool: PadTool::Select, vsel: None, vdrag: false, home: None, poly: vec![], dims: true, from_origin: true, menu_at: None, snap: 0.05, undo: vec![], drag: None, frozen: None, band: None, view: None, shown: None })
    }

    /// The pads as the part's package.
    pub fn package(&self) -> PackageSpec {
        PackageSpec::Explicit { pads: self.pads.clone(), holes: self.holes.clone() }
    }

    fn state(&self) -> State {
        (self.pads.clone(), self.holes.clone(), self.silk.clone())
    }

    /// Keep the state before a change (nothing is kept twice in a row).
    pub fn checkpoint(&mut self) {
        let now = self.state();
        if self.undo.last() != Some(&now) {
            self.undo.push(now);
        }
    }

    pub fn can_undo(&self) -> bool {
        self.undo.last().is_some_and(|u| *u != self.state()) || self.undo.len() > 1
    }

    /// Back to the state before the last change.
    pub fn undo(&mut self) {
        while let Some(s) = self.undo.pop() {
            if s != self.state() {
                (self.pads, self.holes, self.silk) = s;
                break;
            }
        }
        self.fix_picks();
    }

    /// Drops the picks that point past the lists.
    fn fix_picks(&mut self) {
        self.sel = self.sel.filter(|&i| i < self.pads.len());
        let n = self.pads.len();
        self.multi.retain(|&i| i < n && Some(i) != self.sel);
        self.hole = self.hole.filter(|&i| i < self.holes.len());
        self.silk_sel = self.silk_sel.filter(|&i| i < self.silk.len());
        self.vsel = self.vsel.filter(|h| Some(h.0) == self.piece() && self.handle_point(*h).is_some());
    }

    /// The picked piece whose corners are shown: the silk piece, or the polygon pad picked alone.
    pub fn piece(&self) -> Option<Piece> {
        if let Some(i) = self.silk_sel {
            return Some(Piece::Silk(i));
        }
        self.sel.filter(|&i| self.multi.is_empty() && self.pads.get(i).is_some_and(|p| p.shape == "poly")).map(Piece::Pad)
    }

    /// The closed shape of a piece, where it is on the footprint (a silk line has none).
    fn outline(&self, piece: Piece) -> Option<Shape> {
        match piece {
            Piece::Silk(i) => match self.silk.get(i)? {
                SilkShape::Shape { shape } => Some(shape.clone()),
                SilkShape::Line { .. } => None,
            },
            Piece::Pad(i) => pad_outline(self.pads.get(i)?),
        }
    }

    fn set_outline(&mut self, piece: Piece, s: Shape) {
        match piece {
            Piece::Silk(i) => {
                if let Some(SilkShape::Shape { shape }) = self.silk.get_mut(i) {
                    *shape = s;
                }
            }
            Piece::Pad(i) => {
                if let Some(p) = self.pads.get_mut(i) {
                    if let Some(at) = self.home {
                        (p.x, p.y) = at;
                    }
                    set_pad_outline(p, &s);
                }
            }
        }
    }

    /// Is (x, y) on a side of the piece, within `reach` mm?
    fn on_side(&self, piece: Piece, x: f64, y: f64, reach: f64) -> bool {
        self.outline(piece).and_then(|s| s.nearest_edge(Point::new(x, y))).is_some_and(|e| e.2 <= reach)
    }

    /// Picks what a right click at (x, y) is on, unless it is on a side of the picked piece or on a picked pad already.
    fn pick_for_menu(&mut self, x: f64, y: f64, reach: f64) {
        if self.piece().is_some_and(|p| self.on_side(p, x, y, reach)) {
            return;
        }
        if let Some(i) = self.pad_at(x, y) {
            if !self.picked_pads().contains(&i) {
                self.clear_picks();
                self.sel = Some(i);
            }
        } else if let Some(i) = self.silk_at(x, y, reach) {
            self.clear_picks();
            self.silk_sel = Some(i);
        }
    }

    /// Nothing picked.
    pub fn clear_picks(&mut self) {
        (self.sel, self.hole, self.silk_sel, self.vsel) = (None, None, None, None);
        self.multi.clear();
    }

    /// The picked pads: the one shown and the ones picked with it.
    pub fn picked_pads(&self) -> Vec<usize> {
        let mut v: Vec<usize> = self.sel.into_iter().chain(self.multi.iter().copied()).filter(|&i| i < self.pads.len()).collect();
        v.sort_unstable();
        v.dedup();
        v
    }

    /// Adds pad `i` to the picks (or takes it out when it is in).
    pub fn toggle_pad(&mut self, i: usize) {
        if self.sel == Some(i) {
            self.sel = self.multi.pop();
        } else if let Some(k) = self.multi.iter().position(|&j| j == i) {
            self.multi.remove(k);
        } else if let Some(s) = self.sel.replace(i) {
            self.multi.push(s);
        }
    }

    /// Move pad `i` so its centre is at (x, y) on the grid.
    #[cfg(test)]
    pub fn move_to(&mut self, i: usize, x: f64, y: f64) {
        if let Some(p) = self.pads.get_mut(i) {
            (p.x, p.y) = (snap(x, self.snap), snap(y, self.snap));
        }
    }

    /// Moves everything picked by (dx, dy) mm.
    pub fn shift_picked(&mut self, dx: f64, dy: f64) {
        let r6 = |v: f64| (v * 1e6).round() / 1e6;
        for i in self.picked_pads() {
            let p = &mut self.pads[i];
            (p.x, p.y) = (r6(p.x + dx), r6(p.y + dy));
        }
        if let Some(h) = self.hole.and_then(|i| self.holes.get_mut(i)) {
            (h.x, h.y) = (r6(h.x + dx), r6(h.y + dy));
        }
        if let Some(s) = self.silk_sel.and_then(|i| self.silk.get_mut(i)) {
            silk_shift(s, dx, dy);
        }
    }

    /// The point the picked things are dragged by: the shown pad's centre, else the hole's, else the silk piece's.
    fn anchor(&self) -> Option<(f64, f64)> {
        if let Some(p) = self.sel.and_then(|i| self.pads.get(i)) {
            return Some((p.x, p.y));
        }
        if let Some(h) = self.hole.and_then(|i| self.holes.get(i)) {
            return Some((h.x, h.y));
        }
        self.silk_sel.and_then(|i| self.silk.get(i)).map(silk_anchor)
    }

    /// Lines the picked pads up (two or more; three or more to space them).
    pub fn align(&mut self, how: Align) {
        let picked = self.picked_pads();
        if picked.len() < 2 {
            return;
        }
        self.checkpoint();
        let xs: Vec<f64> = picked.iter().map(|&i| self.pads[i].x).collect();
        let ys: Vec<f64> = picked.iter().map(|&i| self.pads[i].y).collect();
        let (x0, x1) = (xs.iter().copied().fold(f64::MAX, f64::min), xs.iter().copied().fold(f64::MIN, f64::max));
        let (y0, y1) = (ys.iter().copied().fold(f64::MAX, f64::min), ys.iter().copied().fold(f64::MIN, f64::max));
        let r6 = |v: f64| (v * 1e6).round() / 1e6;
        let spread = |order: &mut Vec<usize>, key: &dyn Fn(&PadSpec) -> f64, lo: f64, hi: f64, pads: &mut Vec<PadSpec>, set: &dyn Fn(&mut PadSpec, f64)| {
            order.sort_by(|&a, &b| key(&pads[a]).total_cmp(&key(&pads[b])));
            let n = order.len() - 1;
            for (k, &i) in order.iter().enumerate() {
                set(&mut pads[i], r6(lo + (hi - lo) * k as f64 / n as f64));
            }
        };
        let mut order = picked.clone();
        for &i in &picked {
            let p = &mut self.pads[i];
            match how {
                Align::Left => p.x = x0,
                Align::Right => p.x = x1,
                Align::Top => p.y = y1,
                Align::Bottom => p.y = y0,
                Align::CenterX => p.x = r6((x0 + x1) / 2.0),
                Align::CenterY => p.y = r6((y0 + y1) / 2.0),
                Align::SpreadX | Align::SpreadY => {}
            }
        }
        match how {
            Align::SpreadX => spread(&mut order, &|p| p.x, x0, x1, &mut self.pads, &|p, v| p.x = v),
            Align::SpreadY => spread(&mut order, &|p| p.y, y0, y1, &mut self.pads, &|p, v| p.y = v),
            _ => {}
        }
    }

    /// A copy of the picked pad (or of the last one) beside it, with the next pin number, and pick it. In a row of pads the
    /// copy goes on at the row's pitch; a lone pad gets it one pad width plus 0.5 mm to the right.
    pub fn add(&mut self) {
        self.checkpoint();
        let Some(i) = self.sel.or(self.pads.len().checked_sub(1)) else {
            self.pads.push(PadSpec { pin: "1".into(), x: 0.0, y: 0.0, shape: "roundrect".into(), w: 1.0, h: 0.6, r: 0.0, drill: None, slot: 0.0, slot_v: false, poly: vec![] });
            self.clear_picks();
            self.sel = Some(0);
            return;
        };
        let src = self.pads[i].clone();
        // the nearest pad of the same size: the step from it to this one is the row's pitch
        let step = self
            .pads
            .iter()
            .enumerate()
            .filter(|(j, q)| *j != i && (q.w - src.w).abs() < 1e-9 && (q.h - src.h).abs() < 1e-9)
            .map(|(_, q)| (src.x - q.x, src.y - q.y))
            .min_by(|a, b| a.0.hypot(a.1).total_cmp(&b.0.hypot(b.1)))
            .unwrap_or((src.w + 0.5, 0.0));
        let mut p = src;
        p.pin = next_pin(&self.pads);
        (p.x, p.y) = (snap(p.x + step.0, 0.001), snap(p.y + step.1, 0.001));
        self.pads.push(p);
        self.clear_picks();
        self.sel = Some(self.pads.len() - 1);
    }

    /// A hole without plating (a locating peg's) right of the pads, and pick it.
    pub fn add_hole(&mut self) {
        self.checkpoint();
        let (_, y0, x1, y1) = self.bounds();
        let x = snap(x1 + 1.5, self.snap.max(0.05));
        self.holes.push(HoleSpec { x, y: snap((y0 + y1) / 2.0, self.snap.max(0.05)), drill: 1.0, slot: 0.0, slot_v: false });
        self.clear_picks();
        self.hole = Some(self.holes.len() - 1);
    }

    /// Take the picked pads, hole and silk piece away; with a corner of a shape picked, only that corner (when the shape stays
    /// a shape).
    pub fn remove(&mut self) {
        if let Some((piece, v, false)) = self.vsel
            && let Some(mut shape) = self.outline(piece)
        {
            // (a pad's last three corners stay: taking the whole pad away is a click on it and Delete)
            if shape.remove_vertex(v) {
                self.checkpoint();
                self.set_outline(piece, shape);
                self.vsel = None;
                return;
            }
            if matches!(piece, Piece::Pad(_)) {
                return;
            }
        }
        let pads = self.picked_pads();
        if pads.is_empty() && self.hole.is_none() && self.silk_sel.is_none() {
            return;
        }
        self.checkpoint();
        for i in pads.into_iter().rev() {
            self.pads.remove(i);
        }
        if let Some(i) = self.hole.filter(|&i| i < self.holes.len()) {
            self.holes.remove(i);
        }
        if let Some(i) = self.silk_sel.filter(|&i| i < self.silk.len()) {
            self.silk.remove(i);
        }
        self.clear_picks();
    }

    /// The pad under (x, y) mm, the one drawn last (on top) first.
    pub fn pad_at(&self, x: f64, y: f64) -> Option<usize> {
        self.pads
            .iter()
            .enumerate()
            .rev()
            .find(|(_, p)| match pad_outline(p) {
                // (also one that crosses itself for now)
                Some(s) => pcb_core::geom::inside_polygon(&s.flatten(), Point::new(x, y)),
                None => p.pad_shape().is_ok_and(|s| s.contains(x - p.x, y - p.y, 0.0)),
            })
            .map(|(i, _)| i)
    }

    /// The hole without plating under (x, y) mm (a slot counts as its round ends and the part between).
    pub fn hole_at(&self, x: f64, y: f64) -> Option<usize> {
        self.holes.iter().enumerate().rev().find(|(_, h)| {
            let (a, b) = pcb_core::slot_ends(pcb_core::Point::new(h.x, h.y), h.drill, h.slot, h.slot_v);
            let (dx, dy) = (b.x - a.x, b.y - a.y);
            let len2 = dx * dx + dy * dy;
            let t = if len2 > 0.0 { (((x - a.x) * dx + (y - a.y) * dy) / len2).clamp(0.0, 1.0) } else { 0.0 };
            (x - a.x - t * dx).hypot(y - a.y - t * dy) <= h.drill / 2.0
        }).map(|(i, _)| i)
    }

    /// The silk piece within `reach` mm of (x, y), the nearest first.
    pub fn silk_at(&self, x: f64, y: f64, reach: f64) -> Option<usize> {
        self.silk.iter().enumerate().map(|(i, s)| (i, silk_distance(s, x, y))).filter(|(_, d)| *d <= reach).min_by(|a, b| a.1.total_cmp(&b.1)).map(|(i, _)| i)
    }

    /// Picks the pads whose centres are inside the box between two corners (mm), besides the ones picked already when `add`.
    pub fn pick_in_box(&mut self, a: (f64, f64), b: (f64, f64), add: bool) {
        let (x0, x1, y0, y1) = (a.0.min(b.0), a.0.max(b.0), a.1.min(b.1), a.1.max(b.1));
        if !add {
            self.clear_picks();
        }
        let inside: Vec<usize> = self.pads.iter().enumerate().filter(|(_, p)| p.x >= x0 && p.x <= x1 && p.y >= y0 && p.y <= y1).map(|(i, _)| i).collect();
        for i in inside {
            if !self.picked_pads().contains(&i) {
                self.toggle_pad(i);
            }
        }
    }

    /// A silk piece drawn by a drag from `a` to `b` (mm) with the tool on: a line, a rectangle from corner to corner, or a circle from
    /// its centre out. None when too small.
    pub fn new_silk(tool: PadTool, a: (f64, f64), b: (f64, f64)) -> Option<SilkShape> {
        let r = (b.0 - a.0).hypot(b.1 - a.1);
        match tool {
            PadTool::SilkLine if r > 1e-9 => Some(SilkShape::Line { a: [a.0, a.1], b: [b.0, b.1] }),
            PadTool::SilkRect if a.0 != b.0 && a.1 != b.1 => Some(SilkShape::Shape { shape: Shape::rect(a.0.min(b.0), a.1.min(b.1), a.0.max(b.0), a.1.max(b.1), 0.0) }),
            PadTool::SilkCircle if r > 1e-9 => Some(SilkShape::Shape { shape: Shape::circle(Point::new(a.0, a.1), (r * 1e6).round() / 1e6) }),
            _ => None,
        }
    }

    /// The place of a corner or an arc's middle of a piece.
    pub fn handle_point(&self, (piece, v, mid): Handle) -> Option<(f64, f64)> {
        if let Piece::Silk(i) = piece
            && let SilkShape::Line { a, b } = self.silk.get(i)?
        {
            return [a, b].get(v).filter(|_| !mid).map(|p| (p[0], p[1]));
        }
        let vx = *self.outline(piece)?.verts.get(v)?;
        let p = if mid { vx.arc_mid? } else { vx.p };
        Some((p.x, p.y))
    }

    /// Every corner and arc middle of the picked piece.
    fn handles(&self) -> Vec<Handle> {
        let Some(i) = self.piece() else { return vec![] };
        match self.outline(i) {
            Some(shape) => shape.verts.iter().enumerate().flat_map(|(v, vx)| std::iter::once((i, v, false)).chain(vx.arc_mid.map(|_| (i, v, true)))).collect(),
            None => vec![(i, 0, false), (i, 1, false)],
        }
    }

    /// The corner or arc middle of the picked piece within `reach` mm of (x, y).
    pub fn handle_at(&self, x: f64, y: f64, reach: f64) -> Option<Handle> {
        self.handles().into_iter().filter_map(|h| self.handle_point(h).map(|p| (h, (p.0 - x).hypot(p.1 - y)))).filter(|(_, d)| *d <= reach).min_by(|a, b| a.1.total_cmp(&b.1)).map(|(h, _)| h)
    }

    /// Moves a corner or an arc's middle to (x, y) mm.
    pub fn set_handle(&mut self, (piece, v, mid): Handle, x: f64, y: f64) {
        if let Piece::Silk(i) = piece
            && let Some(SilkShape::Line { a, b }) = self.silk.get_mut(i)
        {
            if let Some(p) = [a, b].into_iter().nth(v).filter(|_| !mid) {
                *p = [x, y];
            }
            return;
        }
        let Some(mut shape) = self.outline(piece) else { return };
        if !mid {
            shape.move_vertex(v, Point::new(x, y));
        } else if let Some(vx) = shape.verts.get_mut(v) {
            vx.arc_mid = Some(Point::new(x, y));
        }
        self.set_outline(piece, shape);
    }

    /// Puts a corner on the side of a piece nearest to (x, y), and picks it. False when there is no shape there.
    pub fn insert_corner(&mut self, piece: Piece, x: f64, y: f64) -> bool {
        let Some(mut shape) = self.outline(piece) else { return false };
        let Some((v, at, _)) = shape.nearest_edge(Point::new(x, y)) else { return false };
        self.checkpoint();
        shape.insert_vertex(v, at);
        self.set_outline(piece, shape);
        self.vsel = Some((piece, v + 1, false));
        true
    }

    /// Makes the side of a piece that starts at corner `v` an arc (`arc`) or a straight line.
    pub fn set_side_arc(&mut self, piece: Piece, v: usize, arc: bool) {
        let Some(mut shape) = self.outline(piece) else { return };
        self.checkpoint();
        if arc {
            shape.make_arc(v);
        } else {
            shape.make_line(v);
        }
        self.set_outline(piece, shape);
    }

    /// Rounds or cuts the corners of a piece (`corner`: the one it is for, when not all).
    pub fn soften(&mut self, piece: Piece, corner: Option<usize>, ask: crate::corners::Ask) {
        let Some(mut shape) = self.outline(piece) else { return };
        if ask.apply(&mut shape, corner) {
            self.checkpoint();
            self.set_outline(piece, shape);
            self.vsel = None;
        }
    }

    /// Closes the polygon being drawn into a silk shape or a pad, as the tool says (three corners or more), and picks it.
    pub fn close_poly(&mut self) {
        let pts = std::mem::take(&mut self.poly);
        if pts.len() < 3 {
            return;
        }
        self.checkpoint();
        let shape = Shape::from_points(&pts.iter().map(|p| Point::new(p.0, p.1)).collect::<Vec<_>>());
        self.clear_picks();
        if self.tool == PadTool::PadPoly {
            let mut p = PadSpec { pin: next_pin(&self.pads), x: pts[0].0, y: pts[0].1, shape: "poly".into(), w: 0.0, h: 0.0, r: 0.0, drill: None, slot: 0.0, slot_v: false, poly: vec![] };
            set_pad_outline(&mut p, &shape);
            self.pads.push(p);
            self.sel = Some(self.pads.len() - 1);
            return;
        }
        self.silk.push(SilkShape::Shape { shape });
        self.silk_sel = Some(self.silk.len() - 1);
    }

    /// The dimensions to write for what is picked (mm; `text` mm tall, `gap` mm off what they measure): the step between the shown
    /// pad and the nearest other picked one, one pad's width and height, a silk piece's size or length, a hole's place from the
    /// part's centre, else the span of all the pads.
    pub fn dimensions(&self, text: f64, gap: f64) -> Vec<Dimension> {
        let mk = |a: (f64, f64), b: (f64, f64), dir: DimDir, off: f64| {
            let mut d = Dimension::new(Point::new(a.0, a.1), Point::new(b.0, b.1), off, dir);
            d.text_height = text;
            d
        };
        // a box (x0, y0, x1, y1): its width above it and its height left of it
        let box_dims = |x0: f64, y0: f64, x1: f64, y1: f64| {
            let mut v = vec![];
            if x1 - x0 > 1e-9 {
                v.push(mk((x0, y1), (x1, y1), DimDir::Horizontal, gap));
            }
            if y1 - y0 > 1e-9 {
                // measured upwards: the offset to the left of +y is -x
                v.push(mk((x0, y0), (x0, y1), DimDir::Vertical, gap));
            }
            v
        };
        let picked = self.picked_pads();
        if let Some(i) = self.sel.filter(|_| picked.len() >= 2) {
            let a = &self.pads[i];
            let Some(b) = picked.iter().filter(|&&j| j != i).map(|&j| &self.pads[j]).min_by(|p, q| (p.x - a.x).hypot(p.y - a.y).total_cmp(&(q.x - a.x).hypot(q.y - a.y))) else { return vec![] };
            let (ba, bb) = (pad_box(a), pad_box(b));
            let mut v = vec![];
            if (b.x - a.x).abs() > 1e-9 {
                let top = ba.3.max(bb.3);
                v.push(mk((a.x, a.y), (b.x, b.y), DimDir::Horizontal, top + gap - a.y));
            }
            if (b.y - a.y).abs() > 1e-9 {
                let left = ba.0.min(bb.0);
                v.push(mk((a.x, a.y), (b.x, b.y), DimDir::Vertical, a.x - (left - gap)));
            }
            return v;
        }
        if let Some(p) = self.sel.and_then(|i| self.pads.get(i)) {
            let b = pad_box(p);
            return box_dims(b.0, b.1, b.2, b.3);
        }
        if let Some(h) = self.hole.and_then(|i| self.holes.get(i)) {
            let mut v = vec![];
            if h.x.abs() > 1e-9 {
                v.push(mk((0.0, 0.0), (h.x, h.y), DimDir::Horizontal, h.y.max(0.0) + h.drill / 2.0 + gap));
            }
            if h.y.abs() > 1e-9 {
                v.push(mk((0.0, 0.0), (h.x, h.y), DimDir::Vertical, -(h.x.max(0.0) + h.drill / 2.0 + gap)));
            }
            return v;
        }
        if let Some(s) = self.silk_sel.and_then(|i| self.silk.get(i)) {
            return match s {
                SilkShape::Line { a, b } => {
                    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
                    if dx.hypot(dy) < 1e-9 {
                        vec![]
                    } else if dy.abs() < 1e-9 {
                        vec![mk((a[0], a[1]), (b[0], b[1]), DimDir::Horizontal, gap)]
                    } else if dx.abs() < 1e-9 {
                        vec![mk((a[0], a[1]), (b[0], b[1]), DimDir::Vertical, gap)]
                    } else {
                        vec![mk((a[0], a[1]), (b[0], b[1]), DimDir::Aligned, gap)]
                    }
                }
                SilkShape::Shape { shape } => shape.bounds().map_or(vec![], |(lo, hi)| box_dims(lo.x, lo.y, hi.x, hi.y)),
            };
        }
        if self.pads.len() >= 2 {
            // the span of the pads' centres (the pitch of a two-pad part, a connector's length)
            let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
            for p in &self.pads {
                (x0, y0, x1, y1) = (x0.min(p.x), y0.min(p.y), x1.max(p.x), y1.max(p.y));
            }
            let top = self.pads.iter().map(|p| pad_box(p).3).fold(f64::MIN, f64::max);
            let left = self.pads.iter().map(|p| pad_box(p).0).fold(f64::MAX, f64::min);
            let mut v = vec![];
            if x1 - x0 > 1e-9 {
                v.push(mk((x0, y1), (x1, y1), DimDir::Horizontal, top - y1 + gap));
            }
            if y1 - y0 > 1e-9 {
                v.push(mk((x0, y0), (x0, y1), DimDir::Vertical, x0 - left + gap));
            }
            return v;
        }
        vec![]
    }

    /// How far the shown pad (or the picked hole or silk corner) is from the part's centre, across and up: the numbers a data sheet's
    /// land pattern gives from its centre lines. On the pad's outer sides,
    /// clear of the other pads; beyond the size's dimensions where those are (above and at the left).
    pub fn origin_dimensions(&self, text: f64, gap: f64) -> Vec<Dimension> {
        let corner = self.vsel.filter(|h| matches!(h.0, Piece::Pad(_))).and_then(|h| self.handle_point(h));
        let (x, y, hw, hh) = if let Some((x, y)) = corner {
            (x, y, 0.0, 0.0)
        } else if let Some(p) = self.sel.and_then(|i| self.pads.get(i)) {
            let b = pad_box(p);
            (p.x, p.y, (p.x - b.0).max(b.2 - p.x), (p.y - b.1).max(b.3 - p.y))
        } else if let Some(h) = self.hole.and_then(|i| self.holes.get(i)) {
            if self.dims {
                // (`dimensions` writes a hole's place already)
                return vec![];
            }
            (h.x, h.y, h.drill / 2.0, h.drill / 2.0)
        } else if let Some((x, y)) = self.vsel.and_then(|h| self.handle_point(h)) {
            (x, y, 0.0, 0.0)
        } else {
            return vec![];
        };
        let mk = |dir: DimDir, off: f64| {
            let mut d = Dimension::new(Point::new(0.0, 0.0), Point::new(x, y), off, dir);
            d.text_height = text;
            d
        };
        let beyond = if self.dims { 2.9 * gap } else { gap };
        let mut v = vec![];
        if x.abs() > 1e-9 {
            v.push(mk(DimDir::Horizontal, if y >= 0.0 { y + hh + beyond } else { y - hh - gap }));
        }
        if y.abs() > 1e-9 {
            // (the offset to the left of +y is -x)
            v.push(mk(DimDir::Vertical, if x < 0.0 { -(x - hw - beyond) } else { -(x + hw + gap) }));
        }
        v
    }

    /// The box round the pads, holes and silk: (x0, y0, x1, y1) mm.
    fn bounds(&self) -> (f64, f64, f64, f64) {
        let mut b = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
        let mut add = |x: f64, y: f64, hw: f64, hh: f64| b = (b.0.min(x - hw), b.1.min(y - hh), b.2.max(x + hw), b.3.max(y + hh));
        for p in &self.pads {
            let b = pad_box(p);
            add(b.0, b.1, 0.0, 0.0);
            add(b.2, b.3, 0.0, 0.0);
        }
        for h in &self.holes {
            add(h.x, h.y, (h.drill.max(h.slot)) / 2.0, (h.drill.max(h.slot)) / 2.0);
        }
        for s in &self.silk {
            match s {
                SilkShape::Line { a, b } => {
                    add(a[0], a[1], 0.0, 0.0);
                    add(b[0], b[1], 0.0, 0.0);
                }
                SilkShape::Shape { shape } => {
                    for p in shape.flatten() {
                        add(p.x, p.y, 0.0, 0.0);
                    }
                }
            }
        }
        if b.0 > b.2 {
            (-2.0, -2.0, 2.0, 2.0)
        } else {
            b
        }
    }
}

impl PartForm {
    /// Start editing the pads on the picture, from the pads the form makes now.
    pub(super) fn start_pad_edit(&mut self) {
        match self.to_def().and_then(|d| PadEdit::from_package(&d.package, self.name.trim())) {
            Ok(mut e) => {
                e.silk = self.silk.clone();
                self.pad_edit = Some(e)
            }
            Err(e) => self.pad_edit_error = Some(e),
        }
    }

    /// `--form-pad-edit [pin]`: start the editor with that pin's pad picked (for a screenshot).
    pub fn pad_edit_from_args(&mut self, pin: Option<&str>) {
        self.start_pad_edit();
        if let (Some(e), Some(pin)) = (self.pad_edit.as_mut(), pin) {
            e.sel = e.pads.iter().position(|p| p.pin == pin);
        }
    }

    /// The editor: the notice and the way back, the picture, the boxes of the picked pad and the buttons.
    pub(super) fn pad_edit_ui(&mut self, ui: &mut egui::Ui) {
        // the body's outline on the silkscreen, drawn grey under the hand-drawn lines (to draw beside it)
        let body_silk: Vec<pcb_core::footprints::FpLine> = self
            .to_def()
            .ok()
            .and_then(|d| {
                let b = d.body.clone()?;
                let fp = d.package.build(&d.footprint_name()).ok()?;
                Some(pcb_core::body::body_lines(&b, &fp.pads))
            })
            .unwrap_or_default();
        let Some(mut e) = self.pad_edit.take() else { return };
        let mut stop = false;
        ui.horizontal_wrapped(|ui| {
            ui.label(egui::RichText::new(i18n::tr("寸法の欄の代わりに、この絵のパッドを使います")).small());
            if ui.button(i18n::tr("寸法に戻す")).on_hover_text(i18n::tr("絵で直したパッドを捨てて、寸法の欄 (または標準の形) から作るのに戻します。描いたシルクは残ります")).clicked() {
                stop = true;
            }
        });
        tools(ui, &mut e);
        canvas(ui, &mut e, &body_silk);
        fields(ui, &mut e);
        self.silk = e.silk.clone();
        self.pad_edit = (!stop).then_some(e);
    }
}

/// A length as the canvas writes it: two decimals, or three when the third says something (0.635).
fn length_text(mm: f64) -> String {
    let t = format!("{mm:.3}");
    t.strip_suffix('0').map(str::to_string).unwrap_or(t)
}

/// The tools of the canvas.
const TOOLS: &[(PadTool, crate::icons::Icon, &str, &str)] = &[
    (PadTool::Select, crate::icons::Icon::Select, "選ぶ", "パッド・穴・シルクの線をクリックで選び、ドラッグで動かします"),
    (PadTool::PadPoly, crate::icons::Icon::PadSmd, "パッドを描く", "クリックで角を 1 つずつ置いて、好きな形のパッドを描きます。ダブルクリック (または最初の角をクリック・Enter) で閉じます。Esc でやめます。あとで角を動かす・足す・消す・辺を円弧にすることができます"),
    (PadTool::SilkLine, crate::icons::Icon::Silk, "シルクの線", "ドラッグでシルク (部品の印刷) の線を引きます。外形や向きの印を、データシートの絵のとおりに描くときに"),
    (PadTool::SilkRect, crate::icons::Icon::OutlineRect, "シルクの四角", "ドラッグで、角から角へシルクの四角を描きます (部品の外形に)。あとで角を動かす・足す・辺を円弧にすることができます"),
    (PadTool::SilkCircle, crate::icons::Icon::Hole, "シルクの円", "ドラッグで、中心から外へシルクの円を描きます (1 番ピンの印・丸い部品の外形に)"),
    (PadTool::SilkPoly, crate::icons::Icon::OutlinePoly, "シルク多角形", "クリックで角を 1 つずつ置きます。ダブルクリック (または最初の角をクリック・Enter) で閉じます。Esc でやめます"),
];

/// The bar of tools over the canvas, as over the board; under it what is added and taken away, undo, the whole view and the grid.
fn tools(ui: &mut egui::Ui, e: &mut PadEdit) {
    let items: Vec<_> = TOOLS.iter().map(|t| (Some(t.1), t.2, None)).collect();
    for (t, r) in TOOLS.iter().zip(crate::widgets::segment_row_icons(ui, &items, TOOLS.iter().position(|t| t.0 == e.tool))) {
        if r.on_hover_text(i18n::tr(t.3)).clicked() {
            e.tool = t.0;
            e.band = None;
            e.poly.clear();
        }
    }
    ui.horizontal_wrapped(|ui| {
        if ui.button(i18n::tr("＋ パッド")).on_hover_text(i18n::tr("選んだパッドを写して、となりに置きます (並んだパッドなら同じ間隔で次へ)。ピン番号は次の番号になります。何も選んでいなければ最後のパッドを写します")).clicked() {
            e.add();
        }
        if ui.button(i18n::tr("＋ 穴")).on_hover_text(i18n::tr("めっきなしの穴 (位置決めの足・ねじの穴) を、パッドの右に足します。ドラッグで動かし、径は下の欄で直します")).clicked() {
            e.add_hole();
        }
        let none = e.picked_pads().is_empty() && e.hole.is_none() && e.silk_sel.is_none();
        if crate::widgets::unless(ui, none.then_some("先にパッドか穴かシルクを選んでください"), egui::Button::new(i18n::tr("消す"))).on_hover_text(i18n::tr("選んだパッド・穴・シルクを消します (Delete)")).clicked() {
            e.remove();
        }
        if crate::widgets::unless(ui, (!e.can_undo()).then_some("戻す操作がありません"), egui::Button::new(i18n::tr("元に戻す"))).on_hover_text(i18n::tr("ひとつ前に戻します (Ctrl+Z)")).clicked() {
            e.undo();
        }
        if crate::widgets::unless(ui, e.view.is_none().then_some("いまは全体が見えています"), egui::Button::new(i18n::tr("全体"))).on_hover_text(i18n::tr("パッドと穴の全体が見える大きさに戻します")).clicked() {
            e.view = None;
        }
        ui.separator();
        ui.label(i18n::tr("目盛り"));
        egui::ComboBox::from_id_salt("pad_snap").selected_text(format!("{} mm", e.snap)).width(80.0).show_ui(ui, |ui| {
            for s in SNAPS {
                ui.selectable_value(&mut e.snap, *s, format!("{s} mm"));
            }
        }).response.on_hover_text(i18n::tr("ドラッグと矢印キーで動かすときの目盛りです。データシートの寸法の細かさに合わせます (0.635 と 1.27 は 1.27 mm ピッチの半分と 1 つ)"));
        ui.checkbox(&mut e.dims, i18n::tr("寸法")).on_hover_text(i18n::tr("選んだものの寸法を絵に書きます: 2 つのパッドの間 (ピッチ)、パッドの大きさ、シルクの大きさ、穴の位置 (部品の中心から)。何も選んでいなければ、パッドの並びの端から端まで"));
        ui.checkbox(&mut e.from_origin, i18n::tr("原点から")).on_hover_text(i18n::tr("選んだパッド・穴・シルクの角が、部品の中心 (原点) から横と縦に何 mm の所にあるかを、緑の寸法で書きます。データシートの推奨ランドパターンの、中心線からの寸法と見比べます。ドラッグ中も数字が付いてきます"));
    });
}

/// The picture: pads (pin 1 orange, the picked ones outlined), holes, the silkscreen, the centre cross, and the pointer's position.
fn canvas(ui: &mut egui::Ui, e: &mut PadEdit, body_silk: &[pcb_core::footprints::FpLine]) {
    let (resp, painter) = ui.allocate_painter(Vec2::new(ui.available_width(), 380.0), Sense::click_and_drag());
    let r = resp.rect;
    painter.rect_filled(r, 2.0, Color32::from_rgb(18, 22, 18));
    let c = r.center();
    let mut view = e.frozen.or(e.view).unwrap_or_else(|| {
        let (x0, y0, x1, y1) = e.bounds();
        // room round it for the dimension lines, and for the bar at the foot
        let scale = ((r.width() as f64 - 180.0) / (x1 - x0).max(0.5)).min((r.height() as f64 - 170.0) / (y1 - y0).max(0.5)).min(80.0) as f32;
        View { cx: (x0 + x1) / 2.0, cy: (y0 + y1) / 2.0, scale }
    });
    // the wheel zooms about the pointer; the middle button, or Alt with a drag as on the board, moves the view
    let alt = ui.input(|i| i.modifiers.alt);
    if e.frozen.is_none() && ui.rect_contains_pointer(r) {
        let turn = super::symedit::wheel(ui);
        if let Some(q) = ui.input(|i| i.pointer.hover_pos()).filter(|_| turn != 1.0) {
            let new = (view.scale * turn).clamp(3.0, 600.0);
            let k = (1.0 / view.scale - 1.0 / new) as f64;
            view = View { cx: view.cx + (q.x - c.x) as f64 * k, cy: view.cy - (q.y - c.y) as f64 * k, scale: new };
            e.view = Some(view);
        }
        let pan = ui.input(|i| if i.pointer.middle_down() || alt && i.pointer.primary_down() { i.pointer.delta() } else { Vec2::ZERO });
        if pan != Vec2::ZERO {
            view.cx -= (pan.x / view.scale) as f64;
            view.cy += (pan.y / view.scale) as f64;
            e.view = Some(view);
        }
    }
    e.shown = Some((r, view));
    let to = |x: f64, y: f64| Pos2::new(c.x + ((x - view.cx) as f32) * view.scale, c.y - ((y - view.cy) as f32) * view.scale);
    let from = |p: Pos2| (view.cx + ((p.x - c.x) / view.scale) as f64, view.cy - ((p.y - c.y) / view.scale) as f64);
    let painter = painter.with_clip_rect(r);
    let picked_col = Color32::from_rgb(255, 220, 60);
    // the grid: millimetres, between them the steps things snap to, and the axes through the part's centre (the origin)
    let grey = Color32::from_gray(70);
    let (x0, y1) = from(r.left_top());
    let (x1, y0) = from(r.right_bottom());
    painter.line_segment([to(x0, 0.0), to(x1, 0.0)], Stroke::new(1.0, grey.gamma_multiply(0.7)));
    painter.line_segment([to(0.0, y0), to(0.0, y1)], Stroke::new(1.0, grey.gamma_multiply(0.7)));
    let mut dots = egui::epaint::Mesh::default();
    for (step, size, col) in [(e.snap, 1.0, grey), (1.0, 2.0, Color32::from_gray(110))] {
        if step * view.scale as f64 <= 8.0 {
            continue;
        }
        for i in (x0 / step).ceil() as i64..=(x1 / step).floor() as i64 {
            for j in (y0 / step).ceil() as i64..=(y1 / step).floor() as i64 {
                dots.add_colored_rect(Rect::from_center_size(to(i as f64 * step, j as f64 * step), Vec2::splat(size)), col);
            }
        }
    }
    painter.add(egui::Shape::mesh(dots));
    // the body's outline (grey: it comes from the body boxes, not from here)
    for l in body_silk {
        painter.line_segment([to(l.a.x, l.a.y), to(l.b.x, l.b.y)], Stroke::new(1.0, Color32::from_gray(120)));
    }
    let picked = e.picked_pads();
    for (i, p) in e.pads.iter().enumerate() {
        let ctr = to(p.x, p.y);
        let Ok(shape) = p.pad_shape() else {
            // a polygon whose sides cross for now: only its line, in the colour of a mistake (the box below says what is wrong)
            if let Some(s) = pad_outline(p) {
                painter.add(egui::Shape::closed_line(s.flatten().iter().map(|q| to(q.x, q.y)).collect(), Stroke::new(2.0, crate::theme::error())));
            }
            continue;
        };
        let b = pad_box(p);
        let (w, h) = (b.2 - b.0, b.3 - b.1);
        let size = Vec2::new(w as f32 * view.scale, h as f32 * view.scale);
        let col = if p.pin == "1" { Color32::from_rgb(240, 120, 60) } else { crate::theme::error() };
        let rect = Rect::from_two_pos(to(b.0, b.1), to(b.2, b.3));
        match shape {
            pcb_core::PadShape::Circle { .. } => {
                painter.circle_filled(ctr, size.x / 2.0, col);
            }
            pcb_core::PadShape::Poly(o) => crate::board_editor::fill_poly_pad(&painter, o, |q| to(p.x + q.x, p.y + q.y), col),
            _ => {
                painter.rect_filled(rect, shape.corner_radius() as f32 * view.scale, col);
            }
        }
        if let Some(d) = p.drill {
            let (a, b) = pcb_core::slot_ends(pcb_core::Point::new(p.x, p.y), d, p.slot, p.slot_v);
            crate::board_editor::capsule(&painter, to(a.x, a.y), to(b.x, b.y), d as f32 * view.scale / 2.0, Color32::from_rgb(18, 22, 18), None);
        }
        if picked.contains(&i) {
            let w = if e.sel == Some(i) { 2.0 } else { 1.5 };
            if let pcb_core::PadShape::Poly(o) = shape {
                painter.add(egui::Shape::closed_line(o.points().iter().map(|q| to(p.x + q.x, p.y + q.y)).collect(), Stroke::new(w, picked_col)));
            } else {
                painter.rect_stroke(rect.expand(3.0), 2.0, Stroke::new(w, picked_col), egui::StrokeKind::Outside);
            }
        }
        painter.text(ctr, Align2::CENTER_CENTER, &p.pin, crate::theme::canvas_font(&painter, (size.min_elem() * 0.55).clamp(10.0, 26.0)), Color32::WHITE);
    }
    for (i, h) in e.holes.iter().enumerate() {
        let (a, b) = pcb_core::slot_ends(pcb_core::Point::new(h.x, h.y), h.drill, h.slot, h.slot_v);
        let stroke = if e.hole == Some(i) { Stroke::new(2.5, picked_col) } else { Stroke::new(1.5, Color32::LIGHT_GRAY) };
        crate::board_editor::capsule(&painter, to(a.x, a.y), to(b.x, b.y), h.drill as f32 * view.scale / 2.0, Color32::TRANSPARENT, Some(stroke));
    }
    // the silkscreen drawn by hand (white, as it is printed), the picked piece yellow
    let silk_col = Color32::from_rgb(235, 235, 220);
    let draw_silk = |s: &SilkShape, stroke: Stroke| {
        let pts: Vec<Pos2> = silk_points(s).into_iter().map(|p| to(p.0, p.1)).collect();
        painter.add(egui::Shape::line(pts, stroke));
    };
    for (i, s) in e.silk.iter().enumerate() {
        draw_silk(s, if e.silk_sel == Some(i) { Stroke::new(2.5, picked_col) } else { Stroke::new(1.5, silk_col) });
    }
    // the corners of the picked piece (squares) and the middles of its arcs (circles), as a pour's are drawn
    for h in e.handles() {
        if let Some(p) = e.handle_point(h) {
            let at = to(p.0, p.1);
            let on = e.vsel == Some(h);
            let (fill, edge) = (if on { picked_col } else { Color32::from_rgb(18, 22, 18) }, Stroke::new(1.5, picked_col));
            if h.2 {
                painter.circle(at, 4.0, fill, edge);
            } else {
                painter.rect(Rect::from_center_size(at, Vec2::splat(8.0)), 0.0, fill, edge, egui::StrokeKind::Middle);
            }
        }
    }
    // the polygon being drawn
    if !e.poly.is_empty() {
        let mut pts: Vec<Pos2> = e.poly.iter().map(|p| to(p.0, p.1)).collect();
        if let Some(h) = resp.hover_pos() {
            let (x, y) = from(h);
            pts.push(to(snap(x, e.snap), snap(y, e.snap)));
        }
        painter.add(egui::Shape::line(pts, Stroke::new(2.0, picked_col)));
        painter.circle_stroke(to(e.poly[0].0, e.poly[0].1), 5.0, Stroke::new(1.5, picked_col));
    }
    // the dimensions of what is picked, the size of the text kept on the screen
    let text_mm = 11.0 / view.scale as f64;
    let gap_mm = 14.0 / view.scale as f64;
    // (from the origin also while a pad is dragged: the numbers follow it)
    let sizes = if e.dims && e.drag.is_none() { e.dimensions(text_mm, gap_mm) } else { vec![] };
    let places = if e.from_origin { e.origin_dimensions(text_mm, gap_mm) } else { vec![] };
    for (list, dim_col) in [(sizes, Color32::from_rgb(120, 200, 255)), (places, Color32::from_rgb(150, 225, 140))] {
        for d in list {
            let dr = d.drawing();
            for [a, b] in &dr.lines {
                painter.line_segment([to(a.x, a.y), to(b.x, b.y)], Stroke::new(1.0, dim_col));
            }
            let galley = painter.layout_no_wrap(length_text(d.length()), FontId::proportional(11.0), dim_col);
            let at = to(dr.text_at.x, dr.text_at.y);
            // turned with the dimension line (a vertical one reads from below), centred on its place
            let ang = -(dr.angle.to_radians()) as f32;
            let half = galley.size() / 2.0;
            let rot = egui::emath::Rot2::from_angle(ang);
            let corner = at - rot * half;
            painter.add(egui::epaint::TextShape::new(corner, galley, dim_col).with_angle(ang));
        }
    }
    painter.rect_stroke(r, 2.0, Stroke::new(1.0, Color32::from_gray(80)), egui::StrokeKind::Inside);

    // (only the left button drags things: the middle one moves the view, the right one opens the menu)
    let (grabbed, dragging) = (resp.drag_started_by(egui::PointerButton::Primary), resp.dragged_by(egui::PointerButton::Primary));
    let shift_down = ui.input(|i| i.modifiers.shift);
    if let Some(pos) = resp.interact_pointer_pos().filter(|_| !alt) {
        let (x, y) = from(pos);
        // where the button went down: a drag starts only after the pointer has moved a few pixels
        let (px, py) = from(ui.input(|i| i.pointer.press_origin()).unwrap_or(pos));
        match e.tool {
            PadTool::Select => {
                let reach = 6.0 / view.scale as f64;
                let handle = e.handle_at(px, py, reach);
                if resp.double_clicked() {
                    // a corner on the side of the picked shape
                    if let Some(i) = e.piece().filter(|&i| handle.is_none() && e.on_side(i, px, py, reach)) {
                        e.insert_corner(i, px, py);
                    }
                } else if let Some(h) = handle.filter(|_| grabbed || resp.clicked()) {
                    // a corner or an arc's middle of the picked piece: pick it, and drag it alone
                    e.vsel = Some(h);
                    if grabbed {
                        e.checkpoint();
                        e.vdrag = true;
                        e.home = if let Piece::Pad(i) = h.0 { e.pads.get(i).map(|p| (p.x, p.y)) } else { None };
                        e.frozen = Some(view);
                    }
                } else if grabbed || resp.clicked() {
                    e.vsel = None;
                    // (a little outside a side of the picked polygon pad is still the pad: the double click that puts a corner there starts so)
                    let side = e.piece().and_then(|p| if let Piece::Pad(i) = p { Some(i).filter(|_| e.on_side(p, px, py, reach)) } else { None });
                    if let Some(i) = side.or_else(|| e.pad_at(px, py)) {
                        if shift_down {
                            if resp.clicked() || !picked.contains(&i) {
                                e.toggle_pad(i);
                            }
                        } else if !picked.contains(&i) {
                            e.clear_picks();
                            e.sel = Some(i);
                        } else if e.sel != Some(i) {
                            // a pad of the picked ones: it becomes the one shown, the others stay picked
                            e.toggle_pad(i);
                            e.toggle_pad(i);
                        }
                    } else if let Some(i) = e.hole_at(px, py) {
                        if !shift_down {
                            e.clear_picks();
                        }
                        e.hole = Some(i);
                    } else if let Some(i) = e.silk_at(px, py, reach) {
                        if !shift_down {
                            e.clear_picks();
                        }
                        e.silk_sel = Some(i);
                    } else {
                        if !shift_down {
                            e.clear_picks();
                        }
                        if grabbed {
                            e.band = Some(((px, py), (px, py)));
                            e.frozen = Some(view);
                        }
                    }
                    if grabbed
                        && e.band.is_none()
                        && let Some((ax, ay)) = e.anchor()
                    {
                        e.checkpoint();
                        e.drag = Some((px - ax, py - ay));
                        e.frozen = Some(view);
                    }
                }
                if dragging {
                    if let (true, Some(h)) = (e.vdrag, e.vsel) {
                        e.set_handle(h, snap(x, e.snap), snap(y, e.snap));
                    } else if let Some((a, _)) = e.band {
                        e.band = Some((a, (x, y)));
                    } else if let (Some((gx, gy)), Some((ax, ay))) = (e.drag, e.anchor()) {
                        let (tx, ty) = (snap(x - gx, e.snap), snap(y - gy, e.snap));
                        e.shift_picked(tx - ax, ty - ay);
                    }
                }
            }
            PadTool::SilkPoly | PadTool::PadPoly => {
                let (sx, sy) = (snap(x, e.snap), snap(y, e.snap));
                if resp.double_clicked() {
                    // (the first click of the two put a corner already)
                    e.close_poly();
                } else if resp.clicked() {
                    let first = e.poly.first().copied();
                    if e.poly.len() >= 3 && first.is_some_and(|f| (f.0 - sx).hypot(f.1 - sy) * view.scale as f64 <= 6.0) {
                        e.close_poly();
                    } else if e.poly.last() != Some(&(sx, sy)) {
                        e.poly.push((sx, sy));
                    }
                }
            }
            tool => {
                let (sx, sy) = (snap(px, e.snap), snap(py, e.snap));
                if grabbed {
                    e.band = Some(((sx, sy), (sx, sy)));
                    e.frozen = Some(view);
                }
                if dragging
                    && let Some((a, _)) = e.band
                {
                    e.band = Some((a, (snap(x, e.snap), snap(y, e.snap))));
                }
                if let Some((a, b)) = e.band
                    && let Some(s) = PadEdit::new_silk(tool, a, b)
                {
                    draw_silk(&s, Stroke::new(2.0, picked_col));
                }
            }
        }
    }
    if let Some((a, b)) = e.band.filter(|_| e.tool == PadTool::Select) {
        let band = Rect::from_two_pos(to(a.0, a.1), to(b.0, b.1));
        painter.rect_filled(band, 0.0, Color32::from_rgba_unmultiplied(255, 220, 60, 24));
        painter.rect_stroke(band, 0.0, Stroke::new(1.0, picked_col), egui::StrokeKind::Inside);
    }
    if resp.drag_stopped() {
        if let Some((a, b)) = e.band.take() {
            match e.tool {
                PadTool::Select => e.pick_in_box(a, b, shift_down),
                tool => {
                    if let Some(s) = PadEdit::new_silk(tool, a, b) {
                        e.checkpoint();
                        e.silk.push(s);
                        e.clear_picks();
                        e.silk_sel = Some(e.silk.len() - 1);
                    }
                }
            }
        }
        e.drag = None;
        e.frozen = None;
        e.vdrag = false;
        e.home = None;
    }
    // the right click on the picked shape: its side as an arc or straight, a corner here, the corner away
    if resp.secondary_clicked() {
        e.menu_at = resp.interact_pointer_pos().map(from);
        if let Some((x, y)) = e.menu_at.filter(|_| e.tool == PadTool::Select) {
            e.pick_for_menu(x, y, 8.0 / view.scale as f64);
        }
    }
    let menu_target = e.menu_at.and_then(|(x, y)| {
        let i = e.piece()?;
        let shape = e.outline(i)?;
        let reach = 8.0 / view.scale as f64;
        if let Some(h) = e.handle_at(x, y, reach).filter(|h| !h.2) {
            return Some((i, Err(h.1)));
        }
        let (v, _, d) = shape.nearest_edge(Point::new(x, y))?;
        (d <= reach).then_some((i, Ok((v, shape.verts[v].arc_mid.is_some(), x, y))))
    });
    resp.context_menu(|ui| {
        match menu_target {
            Some((i, Err(v))) => {
                if ui.button(i18n::tr("この角を消す")).on_hover_text(i18n::tr("角を消して、両どなりの辺を 1 本の直線にします (図形が面でなくなるときは消せません)")).clicked() {
                    e.vsel = Some((i, v, false));
                    e.remove();
                    ui.close();
                }
                if let Some(s) = e.outline(i)
                    && let Some(ask) = crate::corners::menu(ui, &s, v)
                {
                    e.soften(i, Some(v), ask);
                }
            }
            Some((i, Ok((v, arc, x, y)))) => {
                if ui.button(i18n::tr(if arc { "この辺を直線にする" } else { "この辺を円弧にする" })).on_hover_text(i18n::tr("辺を直線と円弧で入れ替えます。円弧は、真ん中の丸い印をドラッグしてふくらみを変えます")).clicked() {
                    e.set_side_arc(i, v, !arc);
                    ui.close();
                }
                if ui.button(i18n::tr("ここに角を足す")).on_hover_text(i18n::tr("辺のこの場所に角を足します (ダブルクリックでも足せます)")).clicked() {
                    e.insert_corner(i, x, y);
                    ui.close();
                }
            }
            None => match e.sel.filter(|&i| e.multi.is_empty() && e.pads.get(i).is_some_and(|p| p.shape != "poly" && p.drill.is_none())) {
                Some(i) => {
                    if ui.button(i18n::tr("多角形にする")).on_hover_text(i18n::tr("いまの形の角から、角を自由に動かせるパッドにします。絵の上で、角をドラッグ・辺をダブルクリックで角を足す・右クリックで辺を円弧に。「形」で四角などに戻せます")).clicked() {
                        e.checkpoint();
                        set_pad_shape(&mut e.pads[i], "poly");
                        ui.close();
                    }
                }
                None => {
                    ui.label(i18n::tr("シルクの図形か多角形のパッドの、辺や角の上で右クリックします"));
                }
            },
        }
    });
    // the arrow keys move the picked things by one grid step; Delete takes them away; Ctrl+Z goes back
    if resp.hovered() || resp.has_focus() {
        let (mut dx, mut dy) = (0.0, 0.0);
        let (undo, del) = ui.input_mut(|i| {
            for (k, d) in [(egui::Key::ArrowLeft, (-1.0, 0.0)), (egui::Key::ArrowRight, (1.0, 0.0)), (egui::Key::ArrowUp, (0.0, 1.0)), (egui::Key::ArrowDown, (0.0, -1.0))] {
                if i.consume_key(egui::Modifiers::NONE, k) {
                    (dx, dy) = d;
                }
            }
            (i.consume_key(egui::Modifiers::COMMAND, egui::Key::Z), i.consume_key(egui::Modifiers::NONE, egui::Key::Delete))
        });
        let (enter, esc) = ui.input_mut(|i| (i.consume_key(egui::Modifiers::NONE, egui::Key::Enter), i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)));
        if enter && e.tool.by_corners() {
            e.close_poly();
        }
        if esc {
            e.poly.clear();
        }
        if let (true, Some(h)) = (dx != 0.0 || dy != 0.0, e.vsel)
            && let Some(p) = e.handle_point(h)
        {
            e.checkpoint();
            e.set_handle(h, snap(p.0 + dx * e.snap, e.snap), snap(p.1 + dy * e.snap, e.snap));
        } else if (dx != 0.0 || dy != 0.0) && e.anchor().is_some() {
            e.checkpoint();
            e.shift_picked(dx * e.snap, dy * e.snap);
        }
        if del {
            e.remove();
        }
        if undo {
            e.undo();
        }
    }
    let at = resp.hover_pos().map(from);
    let text = match (e.drag.and(e.sel), at) {
        (Some(i), _) => i18n::trf!("ピン {}: X {:.3}  Y {:.3} mm", e.pads[i].pin, e.pads[i].x, e.pads[i].y),
        (None, Some((x, y))) => format!("X {x:.2}  Y {y:.2} mm"),
        _ => String::new(),
    };
    // the bar at the foot: what a drag does, and where the pointer (or the dragged pad) is
    let bar = Rect::from_min_max(Pos2::new(r.left(), r.bottom() - 22.0), r.right_bottom());
    painter.rect_filled(bar, 0.0, Color32::from_black_alpha(190));
    let what = if e.tool == PadTool::Select { "クリック = 選ぶ (Shift で足す)、空いた所から = 囲む、ホイール = 拡大、中ボタン = 移動" } else { "ドラッグ = 描く (多角形はクリックで角)、ホイール = 拡大、中ボタン = 移動" };
    let at = painter.text(bar.right_center() - Vec2::new(8.0, 0.0), Align2::RIGHT_CENTER, text, FontId::proportional(12.0), Color32::from_gray(220));
    // (on a narrow form the words end before the numbers)
    let room = bar.with_max_x(at.left() - 10.0);
    painter.with_clip_rect(room).text(bar.left_center() + Vec2::new(8.0, 0.0), Align2::LEFT_CENTER, i18n::tr(what), FontId::proportional(12.0), Color32::from_gray(200));
}

/// The boxes of the picked pad (or hole, or silk piece), the grid and the buttons.
fn fields(ui: &mut egui::Ui, e: &mut PadEdit) {
    let n_picked = e.picked_pads().len();
    if n_picked >= 2 {
        ui.horizontal_wrapped(|ui| {
            ui.label(i18n::trf!("{} 個のパッドを", n_picked));
            for (how, label, tip) in ALIGNS {
                let spread = matches!(how, Align::SpreadX | Align::SpreadY);
                if crate::widgets::unless(ui, (spread && n_picked < 3).then_some("等間隔は 3 個から"), egui::Button::new(i18n::tr(label)).small()).on_hover_text(i18n::tr(tip)).clicked() {
                    e.align(*how);
                }
            }
        });
    }
    let before = e.state();
    let touched = std::cell::Cell::new(false);
    let track = |r: egui::Response| {
        if r.drag_started() || r.gained_focus() || r.changed() && !r.dragged() && !r.has_focus() {
            touched.set(true);
        }
        r
    };
    let mm = |ui: &mut egui::Ui, v: &mut f64, tip: &str| {
        track(ui.add(egui::DragValue::new(v).speed(0.01).max_decimals(3).suffix(" mm"))).on_hover_text(i18n::tr(tip));
    };
    if let Some(h) = e.hole.and_then(|i| e.holes.get_mut(i)) {
        egui::Grid::new("hole_edit_fields").num_columns(4).spacing([8.0, 4.0]).show(ui, |ui| {
            ui.label(i18n::tr("めっきなしの穴"));
            ui.end_row();
            ui.label("X");
            mm(ui, &mut h.x, "穴の中心の横の位置。部品の中心から右が +");
            ui.label("Y");
            mm(ui, &mut h.y, "穴の中心の縦の位置。部品の中心から上が +");
            ui.end_row();
            ui.label(i18n::tr("穴径"));
            track(ui.add(egui::DragValue::new(&mut h.drill).speed(0.01).range(0.1..=20.0).max_decimals(2).suffix(" mm"))).on_hover_text(i18n::tr("穴の直径。位置決めの足より 0.1〜0.2 mm 大きくします"));
            ui.label(i18n::tr("長穴の長さ"));
            track(ui.add(egui::DragValue::new(&mut h.slot).speed(0.01).range(0.0..=30.0).max_decimals(2).suffix(" mm"))).on_hover_text(i18n::tr("長穴にするときの全体の長さ (0 で丸い穴)。穴径より長くします"));
            ui.end_row();
            if h.slot > 0.0 {
                ui.label("");
                track(ui.checkbox(&mut h.slot_v, i18n::tr("縦の長穴"))).on_hover_text(i18n::tr("長穴を縦 (Y の向き) にします。外すと横です"));
                ui.end_row();
            }
        });
    } else if let Some(s) = e.silk_sel.and_then(|i| e.silk.get_mut(i)) {
        ui.horizontal_wrapped(|ui| match s {
            SilkShape::Line { a, b } => {
                ui.label(i18n::tr("シルクの線"));
                ui.label("X1");
                mm(ui, &mut a[0], "線の始まりの横の位置");
                ui.label("Y1");
                mm(ui, &mut a[1], "線の始まりの縦の位置 (上が +)");
                ui.label("X2");
                mm(ui, &mut b[0], "線の終わりの横の位置");
                ui.label("Y2");
                mm(ui, &mut b[1], "線の終わりの縦の位置 (上が +)");
            }
            SilkShape::Shape { shape } => {
                ui.label(i18n::trf!("シルクの図形 (角 {} 個)", shape.verts.len()));
                match e.vsel.filter(|h| matches!(h.0, Piece::Silk(i) if Some(i) == e.silk_sel)) {
                    Some((_, v, mid)) => {
                        if let Some(vx) = shape.verts.get_mut(v) {
                            let p = if mid { vx.arc_mid.get_or_insert(vx.p) } else { &mut vx.p };
                            ui.label(i18n::tr(if mid { "円弧の中ほど" } else { "角" }));
                            ui.label("X");
                            mm(ui, &mut p.x, "選んだ点の横の位置");
                            ui.label("Y");
                            mm(ui, &mut p.y, "選んだ点の縦の位置 (上が +)");
                        }
                    }
                    None => {
                        ui.small(i18n::tr("角 (四角の印) をドラッグで動かす・辺をダブルクリックで角を足す・右クリックで辺を円弧に"));
                    }
                }
            }
        });
    } else if let Some(i) = e.sel.filter(|&i| i < e.pads.len()) {
        if pad_fields(ui, &mut e.pads[i], &track) {
            touched.set(true);
        }
        if e.pads[i].shape == "poly" {
            let corner = e.vsel.filter(|h| h.0 == Piece::Pad(i));
            if poly_fields(ui, &mut e.pads[i], corner, &track) {
                touched.set(true);
                e.vsel = None;
            }
        } else if e.vsel.is_some_and(|h| h.0 == Piece::Pad(i)) {
            e.vsel = None;
        }
    } else {
        ui.small(i18n::tr("パッド・穴・シルクを選ぶと、ここで位置と大きさを数字で直せます"));
    }
    // the corners of the picked shape rounded or cut (one step of undo of its own)
    if let Some(piece) = e.piece()
        && let Some(s) = e.outline(piece)
    {
        let corner = e.vsel.filter(|h| h.0 == piece && !h.2).map(|h| h.1);
        if let Some(ask) = crate::corners::row(ui, &[&s], corner.map(|c| (&s, c))) {
            e.soften(piece, corner, ask);
            return;
        }
    }
    if touched.get() {
        // the state before this change goes on the stack once, when the change starts
        let now = e.state();
        let mut keep = e.clone();
        (keep.pads, keep.holes, keep.silk) = before;
        keep.checkpoint();
        e.undo = keep.undo;
        (e.pads, e.holes, e.silk) = now;
    }
}

/// The boxes of one pad: pin number, shape, place, size, corners and hole.
fn pad_fields(ui: &mut egui::Ui, p: &mut PadSpec, track: &dyn Fn(egui::Response) -> egui::Response) -> bool {
    let touched = std::cell::Cell::new(false);
    egui::Grid::new("pad_edit_fields").num_columns(4).spacing([8.0, 4.0]).show(ui, |ui| {
        ui.label(i18n::tr("ピン番号"));
        track(ui.add(egui::TextEdit::singleline(&mut p.pin).desired_width(60.0))).on_hover_text(i18n::tr("「③ ピン」の表の番号と同じにします。シールドの脚など、同じ番号のパッドを何個も置けます"));
        ui.label(i18n::tr("形"));
        let shown = SHAPES.iter().find(|s| s.0 == p.shape).map_or(p.shape.clone(), |s| i18n::tr(s.1).to_string());
        egui::ComboBox::from_id_salt("pad_shape").selected_text(shown).show_ui(ui, |ui| {
            for (key, label, tip) in SHAPES {
                let why = (*key == "poly" && p.drill.is_some()).then_some("穴のあるパッドは多角形にできません (穴のまわりの銅の幅を点検できないため)。先に「めっきの穴」を外します");
                if crate::widgets::unless(ui, why, egui::Button::selectable(p.shape == *key, i18n::tr(label))).on_hover_text(i18n::tr(tip)).clicked() && p.shape != *key {
                    touched.set(true);
                    set_pad_shape(p, key);
                }
            }
        });
        let poly = p.shape == "poly";
        ui.end_row();
        ui.label("X");
        track(ui.add(egui::DragValue::new(&mut p.x).speed(0.01).max_decimals(3).suffix(" mm"))).on_hover_text(i18n::tr(if poly { "パッドの位置 (配線がつながる点) の横の座標。形ごと動きます。部品の中心から右が +" } else { "パッドの中心の横の位置。部品の中心から右が +" }));
        ui.label("Y");
        track(ui.add(egui::DragValue::new(&mut p.y).speed(0.01).max_decimals(3).suffix(" mm"))).on_hover_text(i18n::tr(if poly { "パッドの位置 (配線がつながる点) の縦の座標。形ごと動きます。部品の中心から上が +" } else { "パッドの中心の縦の位置。部品の中心から上が +" }));
        ui.end_row();
        if poly {
            // (the size, the corners and the hole are not its boxes: `poly_fields`)
            return;
        }
        let circle = p.shape == "circle";
        ui.label(i18n::tr(if circle { "直径" } else { "幅" }));
        track(ui.add(egui::DragValue::new(&mut p.w).speed(0.01).range(0.05..=50.0).max_decimals(3).suffix(" mm"))).on_hover_text(i18n::tr("パッドの横の大きさ (円は直径)"));
        if !circle {
            ui.label(i18n::tr("高さ"));
            if p.h <= 0.0 {
                p.h = p.w;
            }
            track(ui.add(egui::DragValue::new(&mut p.h).speed(0.01).range(0.05..=50.0).max_decimals(3).suffix(" mm"))).on_hover_text(i18n::tr("パッドの縦の大きさ"));
        }
        ui.end_row();
        if p.shape == "roundrect" {
            ui.label(i18n::tr("角の丸み"));
            let mut pct = if p.r > 0.0 { p.r * 100.0 } else { pcb_core::ROUNDRECT_DEFAULT * 100.0 };
            let resp = track(ui.add(egui::DragValue::new(&mut pct).speed(0.5).range(1.0..=50.0).max_decimals(0).suffix(" %")));
            let changed = resp.changed();
            resp.on_hover_text(i18n::tr("角の半径を、短い辺に対する割合で。25 % が KiCad と IPC-7351 の既定、50 % で両端が半円になります"));
            if changed {
                p.r = if (pct / 100.0 - pcb_core::ROUNDRECT_DEFAULT).abs() < 1e-9 { 0.0 } else { pct / 100.0 };
            }
            ui.end_row();
        }
        ui.label(i18n::tr("穴"));
        let mut thru = p.drill.is_some();
        if track(ui.checkbox(&mut thru, i18n::tr("めっきの穴"))).on_hover_text(i18n::tr("リード部品の足を通す穴を開けます (表と裏の両方にパッドができます)。外すと面実装のパッドです")).changed() {
            p.drill = thru.then(|| (p.w.min(if p.h > 0.0 { p.h } else { p.w }) * 0.6 * 100.0).round() / 100.0);
            if !thru {
                p.slot = 0.0;
            }
        }
        if let Some(d) = p.drill.as_mut() {
            track(ui.add(egui::DragValue::new(d).speed(0.01).range(0.1..=10.0).max_decimals(2).prefix(i18n::tr("穴径 ")).suffix(" mm"))).on_hover_text(i18n::tr("穴の直径。足の太さより 0.2〜0.4 mm 大きくします"));
        }
        ui.end_row();
        if p.drill.is_none() {
            ui.label("");
            if ui.button(i18n::tr("多角形にする")).on_hover_text(i18n::tr("いまの形の角から、角を自由に動かせるパッドにします。絵の上で、角をドラッグ・辺をダブルクリックで角を足す・右クリックで辺を円弧に。「形」で四角などに戻せます")).clicked() {
                touched.set(true);
                set_pad_shape(p, "poly");
            }
            ui.end_row();
        }
    });
    // (the shape box is a click, not a response to track)
    touched.get()
}

/// The boxes of a polygon pad: its size and area, the picked corner's place, a quarter turn, and what is wrong with it. True when
/// the pad was changed by a button.
fn poly_fields(ui: &mut egui::Ui, p: &mut PadSpec, corner: Option<Handle>, track: &dyn Fn(egui::Response) -> egui::Response) -> bool {
    let mut touched = false;
    match p.pad_shape() {
        Ok(s) => {
            ui.label(i18n::trf!("角 {} 個、全体 {:.2} × {:.2} mm、銅の面積 {:.2} mm²", p.poly.len(), p.w, p.h, s.area()));
        }
        Err(e) => {
            ui.label(egui::RichText::new(i18n::tr_dyn(&e)).color(crate::theme::error()));
        }
    }
    ui.horizontal_wrapped(|ui| {
        let at = corner.and_then(|(_, v, mid)| {
            let vx = pad_outline(p)?.verts.get(v).copied()?;
            Some((v, mid, if mid { vx.arc_mid? } else { vx.p }))
        });
        if let Some((v, mid, mut q)) = at {
            ui.label(i18n::tr(if mid { "円弧の中ほど" } else { "角" }));
            let was = q;
            for (name, c, tip) in [("X", &mut q.x, "選んだ点の横の位置"), ("Y", &mut q.y, "選んだ点の縦の位置 (上が +)")] {
                ui.label(name);
                track(ui.add(egui::DragValue::new(c).speed(0.01).max_decimals(3).suffix(" mm"))).on_hover_text(i18n::tr(tip));
            }
            if q != was
                && let Some(mut s) = pad_outline(p)
            {
                if mid {
                    s.verts[v].arc_mid = Some(q);
                } else {
                    s.move_vertex(v, q);
                }
                set_pad_outline(p, &s);
            }
        } else {
            ui.small(i18n::tr("角 (四角の印) をドラッグで動かす・辺をダブルクリックで角を足す・右クリックで辺を円弧に"));
        }
        if ui.button(i18n::tr("90° 回す")).on_hover_text(i18n::tr("パッドの形を、その位置のまわりに左回りで 90° 回します")).clicked() {
            p.poly = Shape { verts: p.poly.clone() }.rotated90(Point::default()).verts;
            (p.w, p.h) = (p.h, p.w);
            touched = true;
        }
    });
    touched
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chip_form() -> PartForm {
        let mut f = PartForm::default();
        f.name = "TEST".into();
        f.pins_text = "1 A
2 K".into();
        f.pkg = PkgKind::Chip2;
        f
    }

    #[test]
    fn the_grid_and_the_next_pin_number() {
        assert_eq!(snap(0.1234, 0.05), 0.1);
        assert_eq!(snap(0.1 + 0.05, 0.05), 0.15);
        assert_eq!(snap(-1.27 * 1.4, 0.635), -1.905);
        let pad = |pin: &str| PadSpec { pin: pin.into(), x: 0.0, y: 0.0, shape: "rect".into(), w: 1.0, h: 1.0, r: 0.0, drill: None, slot: 0.0, slot_v: false, poly: vec![] };
        assert_eq!(next_pin(&[pad("1"), pad("7"), pad("SH")]), "8");
        assert_eq!(next_pin(&[pad("SH")]), "1");
    }

    #[test]
    fn the_edited_pads_are_saved_as_the_package() {
        let mut f = chip_form();
        f.start_pad_edit();
        let e = f.pad_edit.as_mut().expect("started");
        assert_eq!(e.pads.len(), 2);
        // a chip's pads come in rounded
        assert_eq!(e.pads[0].shape, "roundrect");
        // move pin 2 on the grid, make it a square, add a third next to it at the same pitch
        e.checkpoint();
        e.move_to(1, 1.234, 0.51);
        assert_eq!((e.pads[1].x, e.pads[1].y), (1.25, 0.5));
        e.pads[1].shape = "rect".into();
        e.sel = Some(1);
        e.add();
        let (a, b, c) = (e.pads[0].clone(), e.pads[1].clone(), e.pads[2].clone());
        assert_eq!(c.pin, "3");
        assert!(((c.x - b.x) - (b.x - a.x)).abs() < 1e-9 && ((c.y - b.y) - (b.y - a.y)).abs() < 1e-9, "{a:?} {b:?} {c:?}");
        let def = f.to_def().unwrap();
        let fp = def.package.build("TEST").unwrap();
        assert_eq!(fp.pads.len(), 3);
        // a surface-mount square gets the default corners on the board too
        assert_eq!(fp.pads[1].shape, pcb_core::PadShape::default_round(b.w, b.h));
        assert!(matches!(fp.pads[0].shape, pcb_core::PadShape::RoundRect { .. }));
        // the dimension boxes no longer change the pads
        f.pitch = 9.0;
        assert_eq!(f.to_def().unwrap().package.build("TEST").unwrap().pads[1].pos.x, 1.25);
        // "寸法に戻す"
        f.pad_edit = None;
        assert_eq!(f.to_def().unwrap().package.build("TEST").unwrap().pads.len(), 2);
    }

    #[test]
    fn remove_and_undo() {
        let mut f = chip_form();
        f.start_pad_edit();
        let e = f.pad_edit.as_mut().unwrap();
        let first = e.pads.clone();
        assert!(!e.can_undo());
        e.sel = e.pad_at(e.pads[1].x, e.pads[1].y);
        assert_eq!(e.sel, Some(1));
        e.remove();
        assert_eq!(e.pads.len(), 1);
        assert!(e.can_undo());
        e.undo();
        assert_eq!(e.pads, first);
        // nothing under an empty spot
        assert_eq!(e.pad_at(50.0, 50.0), None);
    }

    /// Holes are picked and moved, silk is drawn and saved with the part, and picked pads line up.
    #[test]
    fn holes_silk_and_lining_up() {
        let mut f = chip_form();
        f.start_pad_edit();
        let e = f.pad_edit.as_mut().unwrap();
        e.add_hole();
        let h = e.hole.unwrap();
        let (hx, hy) = (e.holes[h].x, e.holes[h].y);
        assert_eq!(e.hole_at(hx, hy), Some(h));
        e.shift_picked(0.5, -0.25);
        assert_eq!((e.holes[h].x, e.holes[h].y), (hx + 0.5, hy - 0.25));
        // a silk line and a circle from drags
        e.tool = PadTool::SilkLine;
        let line = PadEdit::new_silk(e.tool, (-1.0, 1.0), (1.0, 1.0)).unwrap();
        assert_eq!(PadEdit::new_silk(PadTool::SilkCircle, (0.0, 0.0), (0.3, 0.4)), Some(SilkShape::Shape { shape: Shape::circle(Point::new(0.0, 0.0), 0.5) }));
        assert_eq!(PadEdit::new_silk(PadTool::SilkLine, (1.0, 1.0), (1.0, 1.0)), None);
        e.silk.push(line.clone());
        assert_eq!(e.silk_at(0.0, 1.05, 0.1), Some(0));
        // pick both pads and line them up on the left one's X, then put them back
        let x0 = e.pads[0].x;
        e.clear_picks();
        e.pick_in_box((-50.0, -50.0), (50.0, 50.0), false);
        assert_eq!(e.picked_pads(), vec![0, 1]);
        e.align(Align::Left);
        assert!(e.pads.iter().all(|p| p.x == x0));
        e.undo();
        assert!(e.pads[1].x != x0);
        // three pads spread evenly
        e.add();
        e.pads[2].x = e.pads[1].x + 5.0;
        e.pick_in_box((-50.0, -50.0), (50.0, 50.0), false);
        e.align(Align::SpreadX);
        let xs: Vec<f64> = e.pads.iter().map(|p| p.x).collect();
        assert!(((xs[1] - xs[0]) - (xs[2] - xs[1])).abs() < 1e-6, "{xs:?}");
        // taking the picks away takes all three pads
        e.remove();
        assert!(e.pads.is_empty());
        e.undo();
        assert_eq!(e.pads.len(), 3);
        // the silk is saved with the part, kept when going back to the dimensions, and drawn on the footprint
        let def = f.to_def().unwrap();
        assert_eq!(def.silk, vec![line.clone()]);
        let ctx = egui::Context::default();
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| f.pad_edit_ui(ui));
        out.textures_delta.clear();
        f.pad_edit = None;
        let def = f.to_def().unwrap();
        assert_eq!(def.silk, vec![line]);
        assert!(def.footprint().unwrap().silk.iter().any(|l| (l.a.x, l.a.y, l.b.x, l.b.y) == (-1.0, 1.0, 1.0, 1.0)));
        assert_eq!(PartForm::from_def(&def).silk, def.silk);
    }

    /// A silk shape is edited the way a pour is: corners moved, put on a side, taken away, a side made an arc; a polygon is closed
    /// from its corners; and the picture's dimensions measure what is picked.
    #[test]
    fn silk_corners_and_dimensions() {
        let mut f = chip_form();
        f.start_pad_edit();
        let e = f.pad_edit.as_mut().unwrap();
        // with nothing picked: the span of the two pads' centres
        let span = e.pads[1].x - e.pads[0].x;
        let d = e.dimensions(0.5, 0.3);
        assert_eq!(d.len(), 1);
        assert!((d[0].length() - span.abs()).abs() < 1e-9);
        // a rectangle, picked: its width and height
        e.silk.push(PadEdit::new_silk(PadTool::SilkRect, (-2.0, -1.0), (2.0, 1.0)).unwrap());
        e.clear_picks();
        e.silk_sel = Some(0);
        let lens: Vec<f64> = e.dimensions(0.5, 0.3).iter().map(|d| (d.length() * 1e6).round() / 1e6).collect();
        assert_eq!(lens, vec![4.0, 2.0]);
        // its corners are handles; one dragged moves alone
        assert_eq!(e.handles().len(), 4);
        let h = e.handle_at(2.0, 1.0, 0.1).expect("the top right corner");
        e.set_handle(h, 3.0, 1.0);
        assert_eq!(e.handle_point(h), Some((3.0, 1.0)));
        // a corner on the bottom side, then taken away again
        assert!(e.insert_corner(Piece::Silk(0), 0.0, -1.0));
        assert_eq!(e.handles().len(), 5);
        e.remove();
        assert_eq!(e.handles().len(), 4, "only the corner went");
        assert_eq!(e.silk.len(), 1);
        // a side made an arc gets a middle point to drag
        e.set_side_arc(Piece::Silk(0), 0, true);
        assert!(e.handles().iter().any(|h| h.2));
        e.undo();
        assert!(!e.handles().iter().any(|h| h.2));
        // a polygon from three clicks
        e.poly = vec![(0.0, 3.0), (1.0, 3.0), (1.0, 4.0)];
        e.close_poly();
        assert!(e.poly.is_empty());
        assert_eq!(e.silk_sel, Some(1));
        assert!(matches!(&e.silk[1], SilkShape::Shape { shape } if shape.verts.len() == 3));
        // two pads picked: the step between them
        e.clear_picks();
        e.sel = Some(0);
        e.multi = vec![1];
        let d = e.dimensions(0.5, 0.3);
        assert!((d[0].length() - span.abs()).abs() < 1e-9);
        // the shape is saved closed
        let def = f.to_def().unwrap();
        let fp = def.footprint().unwrap();
        assert!(fp.silk.len() >= 4 + 3);
    }

    /// Dragging a pad with the mouse moves it on the grid, and Ctrl+Z puts it back.
    #[test]
    fn a_pad_is_dragged_on_the_picture() {
        let mut f = chip_form();
        f.start_pad_edit();
        let ctx = egui::Context::default();
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(900.0, 700.0));
        let frame = |f: &mut PartForm, events: Vec<egui::Event>| {
            let out = ctx.run_ui(egui::RawInput { screen_rect: Some(screen), events, ..Default::default() }, |ui| f.pad_edit_ui(ui));
            let mut out = out;
            out.textures_delta.clear();
        };
        frame(&mut f, vec![]);
        let (r, view) = f.pad_edit.as_ref().unwrap().shown.unwrap();
        let to = |x: f64, y: f64| Pos2::new(r.center().x + ((x - view.cx) as f32) * view.scale, r.center().y - ((y - view.cy) as f32) * view.scale);
        let (x0, y0) = { let p = &f.pad_edit.as_ref().unwrap().pads[1]; (p.x, p.y) };
        let start = to(x0, y0);
        let end = start + Vec2::new(view.scale * 0.5, -view.scale * 0.3); // 0.5 mm right, 0.3 mm up
        let button = |pos: Pos2, pressed: bool| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        frame(&mut f, vec![egui::Event::PointerMoved(start)]);
        frame(&mut f, vec![button(start, true)]);
        for k in 1..=6 {
            frame(&mut f, vec![egui::Event::PointerMoved(start + (end - start) * (k as f32 / 6.0))]);
        }
        frame(&mut f, vec![button(end, false)]);
        let e = f.pad_edit.as_ref().unwrap();
        assert_eq!(e.sel, Some(1));
        let p = &e.pads[1];
        assert!((p.x - snap(x0 + 0.5, 0.05)).abs() < 1e-9 && (p.y - snap(y0 + 0.3, 0.05)).abs() < 1e-9, "({}, {}) from ({x0}, {y0})", p.x, p.y);
        frame(&mut f, vec![egui::Event::Key { key: egui::Key::Z, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::COMMAND }]);
        let p = &f.pad_edit.as_ref().unwrap().pads[1];
        assert_eq!((p.x, p.y), (x0, y0));
    }

    /// A pad's place from the part's centre is written as two dimensions; a pad on an axis has only the other one.
    #[test]
    fn the_place_from_the_origin_is_written() {
        let mut f = chip_form();
        f.start_pad_edit();
        let e = f.pad_edit.as_mut().unwrap();
        assert!(e.origin_dimensions(0.5, 0.3).is_empty(), "nothing picked");
        e.sel = Some(1);
        (e.pads[1].x, e.pads[1].y) = (1.5, -0.4);
        let len = |e: &PadEdit| e.origin_dimensions(0.5, 0.3).iter().map(|d| (d.length() * 1000.0).round() / 1000.0).collect::<Vec<_>>();
        assert_eq!(len(e), [1.5, 0.4]);
        assert_eq!([1.5, 0.635, 2.7].map(length_text), ["1.50", "0.635", "2.70"]);
        // the lines are off the pad: X under it, Y at its right
        let (w, h) = e.pads[1].pad_shape().unwrap().size();
        let d = e.origin_dimensions(0.5, 0.3);
        let has = |d: &Dimension, on: &dyn Fn(Point) -> bool| d.drawing().lines.iter().any(|l| on(l[0]) && on(l[1]));
        assert!(has(&d[0], &|p| (p.y - (-0.4 - h / 2.0 - 0.3)).abs() < 1e-6), "{:?}", d[0].drawing());
        assert!(has(&d[1], &|p| (p.x - (1.5 + w / 2.0 + 0.3)).abs() < 1e-6), "{:?}", d[1].drawing());
        // at the upper left they go outwards, beyond the size's
        (e.pads[1].x, e.pads[1].y) = (-1.5, 0.4);
        let d = e.origin_dimensions(0.5, 0.3);
        assert!(has(&d[0], &|p| p.y > 0.4 + h / 2.0 + 0.6) && has(&d[1], &|p| p.x < -1.5 - w / 2.0 - 0.6));
        e.pads[1].y = 0.0;
        assert_eq!(len(e), [1.5]);
    }

    /// The wheel zooms about the pointer, the middle button moves the view, and no pad is moved by either.
    #[test]
    fn the_wheel_and_the_middle_button_change_only_the_view() {
        let mut f = chip_form();
        f.start_pad_edit();
        let ctx = egui::Context::default();
        let frame = |f: &mut PartForm, events: Vec<egui::Event>| {
            let screen_rect = Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(900.0, 700.0)));
            let mut out = ctx.run_ui(egui::RawInput { screen_rect, events, ..Default::default() }, |ui| f.pad_edit_ui(ui));
            out.textures_delta.clear();
        };
        frame(&mut f, vec![]);
        let pads = f.pad_edit.as_ref().unwrap().pads.clone();
        let shown = |f: &PartForm| f.pad_edit.as_ref().unwrap().shown.unwrap();
        let (r, first) = shown(&f);
        let off = Vec2::new(80.0, -40.0);
        let q = r.center() + off;
        frame(&mut f, vec![egui::Event::PointerMoved(q)]);
        frame(&mut f, vec![egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: Vec2::new(0.0, 60.0), phase: egui::TouchPhase::Move, modifiers: Default::default() }]);
        // (the wheel's turn arrives smoothed, over several frames)
        for _ in 0..60 {
            frame(&mut f, vec![]);
        }
        let (_, near) = shown(&f);
        let under = |v: View| (v.cx + (off.x / v.scale) as f64, v.cy - (off.y / v.scale) as f64);
        let (a, b) = (under(first), under(near));
        assert!(near.scale > first.scale && (a.0 - b.0).abs() < 1e-3 && (a.1 - b.1).abs() < 1e-3, "{first:?} {near:?}");
        let button = |pressed| egui::Event::PointerButton { pos: q, button: egui::PointerButton::Middle, pressed, modifiers: Default::default() };
        frame(&mut f, vec![button(true)]);
        frame(&mut f, vec![egui::Event::PointerMoved(q + Vec2::new(30.0, 0.0))]);
        frame(&mut f, vec![button(false)]);
        let (_, moved) = shown(&f);
        assert!((near.cx - moved.cx - (30.0 / near.scale) as f64).abs() < 1e-3, "{near:?} {moved:?}");
        assert_eq!(f.pad_edit.as_ref().unwrap().pads, pads);
    }

    /// Only the left button drags: the middle one over a pad moves the view all the way, the right one does nothing.
    #[test]
    fn the_other_buttons_move_no_pad() {
        let mut f = chip_form();
        f.start_pad_edit();
        let ctx = egui::Context::default();
        let frame = |f: &mut PartForm, events: Vec<egui::Event>| {
            let screen_rect = Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(900.0, 700.0)));
            let mut out = ctx.run_ui(egui::RawInput { screen_rect, events, ..Default::default() }, |ui| f.pad_edit_ui(ui));
            out.textures_delta.clear();
        };
        frame(&mut f, vec![]);
        let pads = f.pad_edit.as_ref().unwrap().pads.clone();
        for (b, pans) in [(egui::PointerButton::Secondary, 0.0), (egui::PointerButton::Middle, 60.0)] {
            let (r, view) = f.pad_edit.as_ref().unwrap().shown.unwrap();
            let q = r.center() + Vec2::new((pads[1].x - view.cx) as f32, -(pads[1].y - view.cy) as f32) * view.scale;
            let button = |pos, pressed| egui::Event::PointerButton { pos, button: b, pressed, modifiers: Default::default() };
            frame(&mut f, vec![egui::Event::PointerMoved(q)]);
            frame(&mut f, vec![button(q, true)]);
            for k in 1..=6 {
                frame(&mut f, vec![egui::Event::PointerMoved(q + Vec2::new(10.0 * k as f32, 0.0))]);
            }
            frame(&mut f, vec![button(q + Vec2::new(60.0, 0.0), false)]);
            frame(&mut f, vec![]);
            let e = f.pad_edit.as_ref().unwrap();
            assert_eq!(e.pads, pads, "{b:?}");
            let (_, now) = e.shown.unwrap();
            assert!((view.cx - now.cx - pans / view.scale as f64).abs() < 1e-3, "{b:?} {view:?} {now:?}");
        }
    }

    fn area(e: &PadEdit, i: usize) -> f64 {
        e.pads[i].pad_shape().unwrap().area()
    }

    #[test]
    fn a_pad_becomes_a_polygon_and_its_corners_are_edited() {
        let mut f = chip_form();
        f.start_pad_edit();
        let e = f.pad_edit.as_mut().expect("started");
        (e.pads[0].shape, e.pads[0].x, e.pads[0].y, e.pads[0].w, e.pads[0].h) = ("rect".into(), 1.0, 0.0, 2.0, 1.0);
        e.sel = Some(0);
        assert!(e.handles().is_empty(), "a rectangle has no corners to drag");
        set_pad_shape(&mut e.pads[0], "poly");
        assert_eq!((e.piece(), e.handles().len()), (Some(Piece::Pad(0)), 4));
        assert_eq!((e.pads[0].x, e.pads[0].y, e.pads[0].w, e.pads[0].h), (1.0, 0.0, 2.0, 1.0));
        // a corner dragged out: the position stays (it is still well in the copper), the box follows
        let h = e.handle_at(2.0, 0.5, 0.05).expect("the top right corner");
        e.set_handle(h, 3.0, 0.5);
        assert_eq!((e.pads[0].x, e.pads[0].w), (1.0, 3.0));
        assert!((area(e, 0) - 2.5).abs() < 1e-9);
        // a corner put on the bottom side and pushed in over the position: the position moves to where there is copper
        assert!(e.insert_corner(Piece::Pad(0), 1.0, -0.5));
        e.set_handle(e.vsel.unwrap(), 1.0, 0.3);
        let p = e.pads[0].clone();
        assert!((p.x, p.y) != (1.0, 0.0) && p.pad_shape().is_ok(), "{p:?}");
        assert_eq!(pad_box(&p), (0.0, -0.5, 3.0, 0.5), "the copper did not move");
        // that corner away again (Delete), a side round, and back
        e.remove();
        assert!((area(e, 0) - 2.5).abs() < 1e-9 && e.pads.len() == 2);
        e.set_side_arc(Piece::Pad(0), 0, true);
        assert!(area(e, 0) > 2.6);
        e.undo();
        assert!((area(e, 0) - 2.5).abs() < 1e-9);
        // sides that cross are kept while they are drawn, but the part says what is wrong
        let n = e.outline(Piece::Pad(0)).unwrap().verts.len();
        let far = (0..n).map(|v| (Piece::Pad(0), v, false)).find(|h| e.handle_point(*h) == Some((3.0, 0.5))).unwrap();
        let was = e.pads[0].x;
        e.set_handle(far, 0.5, -2.0);
        assert!(e.pads[0].pad_shape().unwrap_err().contains("交わ"));
        assert!(e.package().build("X").unwrap_err().contains("ピン 1"));
        assert_eq!(e.pads[0].x, was, "the position waits for an outline without crossings");
        e.set_handle(far, 2.0, 0.5);
        // a corner dragged over the position and on: the position is where it was when the drag began
        let s = e.outline(Piece::Pad(0)).unwrap();
        (e.pads[0].x, e.pads[0].y) = (1.0, 0.0);
        e.set_outline(Piece::Pad(0), s);
        assert!(e.insert_corner(Piece::Pad(0), 1.0, -0.5));
        e.home = Some((1.0, 0.0));
        e.set_handle(e.vsel.unwrap(), 1.0, 0.3);
        assert!(e.pads[0].x != 1.0);
        e.set_handle(e.vsel.unwrap(), 1.0, -0.5);
        assert_eq!((e.pads[0].x, e.pads[0].y), (1.0, 0.0));
        e.home = None;
        e.remove();
        // a right click picks what it is on; on a side of the picked pad it changes nothing
        e.pick_for_menu(e.pads[1].x, e.pads[1].y, 0.05);
        assert_eq!(e.sel, Some(1));
        e.pick_for_menu(1.8, 0.0, 0.05);
        assert_eq!(e.sel, Some(0));
        e.pick_for_menu(0.0, 0.4, 0.05);
        assert_eq!((e.sel, e.multi.len()), (Some(0), 0));
        // back to a rectangle: the box
        set_pad_shape(&mut e.pads[0], "rect");
        assert_eq!((e.pads[0].x, e.pads[0].y, e.pads[0].w, e.pads[0].h, e.pads[0].poly.len()), (1.0, 0.0, 2.0, 1.0, 0));
        // corners rounded: one, then what is left of them, each a step of undo; the pad's position stays
        set_pad_shape(&mut e.pads[0], "poly");
        let ask = |all: bool| crate::corners::Ask { all, how: pcb_core::shape::Soften::Round, size: 0.25 };
        let lost = 0.0625 * (1.0 - std::f64::consts::FRAC_PI_4);
        e.soften(Piece::Pad(0), Some(0), ask(false));
        assert!((area(e, 0) - (2.0 - lost)).abs() < 2e-3 && e.pads[0].poly.len() == 5);
        e.soften(Piece::Pad(0), None, ask(true));
        assert!((area(e, 0) - (2.0 - 4.0 * lost)).abs() < 5e-3 && e.pads[0].x == 1.0, "{}", area(e, 0));
        e.undo();
        e.undo();
        assert_eq!((area(e, 0), e.pads[0].poly.len()), (2.0, 4));
        set_pad_shape(&mut e.pads[0], "rect");
        // a circle keeps its arcs; a pad with a hole stays what it is
        set_pad_shape(&mut e.pads[1], "circle");
        let d = e.pads[1].w;
        set_pad_shape(&mut e.pads[1], "poly");
        assert!((area(e, 1) - std::f64::consts::PI * d * d / 4.0).abs() < 0.02 * d * d && e.pads[1].poly.iter().all(|v| v.arc_mid.is_some()));
        e.pads[0].drill = Some(0.3);
        set_pad_shape(&mut e.pads[0], "poly");
        assert_eq!(e.pads[0].shape, "rect");
    }

    #[test]
    fn a_pad_drawn_corner_by_corner_is_saved_with_the_part() {
        let mut f = chip_form();
        f.start_pad_edit();
        let e = f.pad_edit.as_mut().expect("started");
        e.tool = PadTool::PadPoly;
        e.poly = vec![(3.0, -1.0), (7.0, -1.0), (7.0, 0.0), (4.0, 0.0), (4.0, 3.0), (3.0, 3.0)];
        e.close_poly();
        assert_eq!((e.sel, e.pads[2].pin.as_str(), e.silk.len()), (Some(2), "3", 0));
        assert!((area(e, 2) - 7.0).abs() < 1e-9);
        assert!(e.pad_at(6.5, -0.5) == Some(2) && e.pad_at(3.5, 2.5) == Some(2) && e.pad_at(5.5, 1.5).is_none(), "an L");
        // moved as one, a copy beside it
        e.shift_picked(1.0, 0.0);
        assert_eq!(pad_box(&e.pads[2]), (4.0, -1.0, 8.0, 3.0));
        e.remove();
        assert_eq!(e.pads.len(), 2, "the whole pad: no corner is picked");
        e.undo();
        // through the part's file and back into the form
        f.pins_text = "1 A\n2 K\n3 T".into();
        let def = f.to_def().expect("a part");
        let back: part_lib::PartDef = serde_json::from_str(&serde_json::to_string(&def).unwrap()).unwrap();
        let fp = back.footprint().unwrap();
        assert!(matches!(fp.pads[2].shape, pcb_core::PadShape::Poly(o) if (o.area() - 7.0).abs() < 1e-9));
        let e = PadEdit::from_package(&back.package, "X").unwrap();
        assert_eq!(e.pads[2].poly.len(), 6);
    }
}
