use crate::polypad::PolyPad;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Default, Serialize, Deserialize)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

impl Point {
    pub fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }
    pub fn dist(self, o: Point) -> f64 {
        ((self.x - o.x).powi(2) + (self.y - o.y).powi(2)).sqrt()
    }
}

/// A face of the board, or (for copper only: tracks and zones) an inner copper layer.
/// `Inner(n)` counts from the top, 1-based; it is only valid up to `Board::inner_layers`.
/// Parts, pads and silkscreen are always `Top` or `Bottom`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Side {
    Top,
    Bottom,
    Inner(u8),
}

impl Side {
    /// The other face. An inner layer has no other face, so it stays.
    pub fn flip(self) -> Side {
        match self {
            Side::Top => Side::Bottom,
            Side::Bottom => Side::Top,
            inner => inner,
        }
    }

    /// The face a part, pad or silkscreen goes on when this layer is being worked on (inner layers have none: the top).
    pub fn outer(self) -> Side {
        if self.is_inner() { Side::Top } else { self }
    }

    /// Name for the screen: 表面 / 内層1 / 裏面.
    pub fn label(self) -> String {
        match self {
            Side::Top => "表面".into(),
            Side::Bottom => "裏面".into(),
            Side::Inner(n) => format!("内層{n}"),
        }
    }

    pub fn is_inner(self) -> bool {
        matches!(self, Side::Inner(_))
    }

    /// The word for the command line and the files: top / bottom / inner1 ...
    pub fn key(self) -> String {
        match self {
            Side::Top => "top".into(),
            Side::Bottom => "bottom".into(),
            Side::Inner(n) => format!("inner{n}"),
        }
    }

    /// The layer a word names (`key`; "outer" is not a layer).
    pub fn from_key(s: &str) -> Option<Side> {
        match s.trim().to_ascii_lowercase().as_str() {
            "top" => Some(Side::Top),
            "bottom" => Some(Side::Bottom),
            k => k.strip_prefix("inner").and_then(|n| n.parse::<u8>().ok()).filter(|n| *n >= 1).map(Side::Inner),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum PadShape {
    Circle { d: f64 },
    Rect { w: f64, h: f64 },
    Oval { w: f64, h: f64 },
    /// A rectangle with rounded corners; `r` is the corner radius as a fraction of the shorter side (0..=0.5, KiCad's default 0.25).
    RoundRect { w: f64, h: f64, r: f64 },
    /// Any outline, relative to the pad's position (which is in the copper, not always in the middle).
    Poly(PolyPad),
}

/// The corner ratio KiCad and IPC-7351 use by default for rounded-rectangle pads.
pub const ROUNDRECT_DEFAULT: f64 = 0.25;
/// The largest corner radius (mm) of the default rounding: IPC-7351C and KiCad's footprint library round 25 % of the shorter
/// side but never more than 0.25 mm, so a big pad keeps most of its flat edges (and the room for a track's fillets).
pub const ROUNDRECT_MAX_RADIUS: f64 = 0.25;
/// The corner radius (mm) of a through-hole pad's square (pin 1): small, so it stays a square beside the round pads. TI's
/// land patterns round such a square by 0.05 mm (J0014A's "(R.002) TYP"); 0.1 mm is a little more, still far from round.
pub const THT_CORNER_RADIUS: f64 = 0.1;

impl PadShape {
    /// Bounding box size (w, h) of a box centred on the pad's position. For a polygon, whose position is not always its middle,
    /// that is the smallest such box that holds it (so nothing sticks out of it); [`PadShape::bounds`] is the tight one.
    pub fn size(&self) -> (f64, f64) {
        match *self {
            PadShape::Circle { d } => (d, d),
            PadShape::Rect { w, h } | PadShape::Oval { w, h } | PadShape::RoundRect { w, h, .. } => (w, h),
            PadShape::Poly(p) => {
                let (lo, hi) = p.bounds();
                (2.0 * hi.x.max(-lo.x), 2.0 * hi.y.max(-lo.y))
            }
        }
    }

    /// The box round the copper, relative to the pad's position: its low and high corner.
    pub fn bounds(&self) -> (Point, Point) {
        if let PadShape::Poly(p) = self {
            return p.bounds();
        }
        let (w, h) = self.size();
        (Point::new(-w / 2.0, -h / 2.0), Point::new(w / 2.0, h / 2.0))
    }

    /// Whether the pad has straight sides facing left, right, up and down that a track can leave at a right angle: not a round
    /// pad, and not a polygon (a track goes to its position from wherever it comes).
    pub fn has_sides(&self) -> bool {
        !matches!(self, PadShape::Circle { .. } | PadShape::Poly(_))
    }

    /// The corner radius in mm: half the shorter side for a circle or an oval, 0 for a rectangle or a polygon.
    pub fn corner_radius(&self) -> f64 {
        match *self {
            PadShape::Circle { d } => d / 2.0,
            PadShape::Rect { .. } | PadShape::Poly(_) => 0.0,
            PadShape::Oval { w, h } => w.min(h) / 2.0,
            PadShape::RoundRect { w, h, r } => r.clamp(0.0, 0.5) * w.min(h),
        }
    }

    /// The copper area in mm².
    pub fn area(&self) -> f64 {
        if let PadShape::Poly(p) = self {
            return p.area();
        }
        let (w, h) = self.size();
        let r = self.corner_radius();
        w * h - (4.0 - std::f64::consts::PI) * r * r
    }

    /// Whether the point `(dx, dy)` from the pad's centre is inside the pad shrunk by `margin` on every side.
    pub fn contains(&self, dx: f64, dy: f64, margin: f64) -> bool {
        if let PadShape::Poly(p) = self {
            return p.distance(Point::new(dx, dy)) <= -margin + 1e-12;
        }
        let (w, h) = self.size();
        // the shrunk shape: corners of radius r - margin (sharp once that is used up) round a smaller core
        let r = (self.corner_radius() - margin).max(0.0);
        let (hw, hh) = (w / 2.0 - margin - r, h / 2.0 - margin - r);
        if hw < -1e-12 || hh < -1e-12 {
            return false;
        }
        (dx.abs() - hw).max(0.0).hypot((dy.abs() - hh).max(0.0)) <= r + 1e-12
    }

    /// A rectangle, sharp or with rounded corners (its sides are straight, so a track can run into it square).
    pub fn is_rectangular(&self) -> bool {
        matches!(self, PadShape::Rect { .. } | PadShape::RoundRect { .. })
    }

    /// A pad as the built-in footprints make it: a sharp rectangle without a hole gets corners of the default ratio
    /// (KiCad's and IPC-7351's); one with a hole (the square that marks pin 1) gets the small ones of
    /// [`THT_CORNER_RADIUS`], so it still reads as a square; other shapes are kept.
    pub fn default_corners(self, drill: Option<f64>) -> PadShape {
        match self {
            PadShape::Rect { w, h } if drill.is_none() => PadShape::default_round(w, h),
            PadShape::Rect { w, h } => PadShape::tht_round(w, h),
            s => s,
        }
    }

    /// A `w` x `h` rectangle of a through-hole pad with corners of [`THT_CORNER_RADIUS`] (a smaller ratio of a bigger pad).
    pub fn tht_round(w: f64, h: f64) -> PadShape {
        let short = w.min(h);
        if short <= 0.0 {
            return PadShape::Rect { w, h };
        }
        PadShape::RoundRect { w, h, r: (THT_CORNER_RADIUS / short).min(ROUNDRECT_DEFAULT) }
    }

    /// A `w` x `h` rectangle with the default corners: 25 % of the shorter side, at most [`ROUNDRECT_MAX_RADIUS`] (the ratio
    /// is stored, so a big pad gets a smaller one).
    pub fn default_round(w: f64, h: f64) -> PadShape {
        let short = w.min(h);
        let r = if short > 0.0 { (ROUNDRECT_DEFAULT * short).min(ROUNDRECT_MAX_RADIUS) / short } else { ROUNDRECT_DEFAULT };
        PadShape::RoundRect { w, h, r }
    }

    /// The same shape turned 90°.
    pub fn rotated90(&self) -> PadShape {
        match *self {
            PadShape::Circle { d } => PadShape::Circle { d },
            PadShape::Rect { w, h } => PadShape::Rect { w: h, h: w },
            PadShape::Oval { w, h } => PadShape::Oval { w: h, h: w },
            PadShape::RoundRect { w, h, r } => PadShape::RoundRect { w: h, h: w, r },
            PadShape::Poly(p) => PadShape::Poly(p.rotated90()),
        }
    }

    /// The same shape as a part on the bottom has it: left and right swapped.
    pub fn mirrored(&self) -> PadShape {
        match *self {
            PadShape::Poly(p) => PadShape::Poly(p.mirrored()),
            s => s,
        }
    }

    /// The shape of a footprint's pad once the part is placed: swapped left to right on the bottom, then `rot` quarter turns.
    pub fn placed(&self, rot: u8, bottom: bool) -> PadShape {
        let s = if bottom { self.mirrored() } else { *self };
        (0..rot % 4).fold(s, |s, _| s.rotated90())
    }

    /// The same shape `d` larger on every side (a mask opening, a clearance), keeping the corners concentric.
    pub fn grown(&self, d: f64) -> PadShape {
        match *self {
            PadShape::Circle { d: dd } => PadShape::Circle { d: dd + 2.0 * d },
            PadShape::Rect { w, h } => PadShape::Rect { w: w + 2.0 * d, h: h + 2.0 * d },
            PadShape::Oval { w, h } => PadShape::Oval { w: w + 2.0 * d, h: h + 2.0 * d },
            PadShape::RoundRect { w, h, .. } => {
                let (nw, nh) = ((w + 2.0 * d).max(0.0), (h + 2.0 * d).max(0.0));
                let rad = (self.corner_radius() + d).max(0.0);
                let short = nw.min(nh);
                PadShape::RoundRect { w: nw, h: nh, r: if short > 0.0 { (rad / short).min(0.5) } else { 0.0 } }
            }
            // (shrunk to nothing: no copper)
            PadShape::Poly(p) => p.grown(d).map_or(PadShape::Circle { d: 0.0 }, PadShape::Poly),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Track {
    pub side: Side,
    pub a: Point,
    pub b: Point,
    pub width: f64,
}

/// A pad. `drill: Some(_)` makes it a plated through-hole pad present on both
/// copper layers; `drill: None` is an SMD pad on `side`.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Pad {
    pub pos: Point,
    pub shape: PadShape,
    pub drill: Option<f64>,
    /// With a drill: a plated slot `slot` long (and `drill` wide), along x or, with `slot_v`, along y. 0 = round hole.
    #[serde(default)]
    pub slot: f64,
    #[serde(default)]
    pub slot_v: bool,
    pub side: Side,
    /// Owning part (empty for a loose pad) and its pin name.
    #[serde(default)]
    pub refdes: String,
    #[serde(default)]
    pub pin: String,
    /// Net name from the schematic (empty = unassigned).
    #[serde(default)]
    pub net: String,
    /// Diameter of a round solder-mask opening of its own (a fiducial: bare copper with a clear ring round it, which pours keep
    /// out of too). 0: the pad's shape grown by the board's mask expansion.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub mask_open: f64,
}

impl Pad {
    pub fn new(pos: Point, shape: PadShape, drill: Option<f64>, side: Side) -> Self {
        Self { pos, shape, drill, slot: 0.0, slot_v: false, side, refdes: String::new(), pin: String::new(), net: String::new(), mask_open: 0.0 }
    }

    /// Whether `p` is on the pad, within `tol` mm of its edge. (The corners a round or rounded pad leaves out of its box count as
    /// the pad: a track that ends there touches it with its width.) A polygon's own outline counts, notches and all.
    pub fn covers(&self, p: Point, tol: f64) -> bool {
        let (dx, dy) = (p.x - self.pos.x, p.y - self.pos.y);
        let (w, h) = self.shape.size();
        dx.abs() <= w / 2.0 + tol && dy.abs() <= h / 2.0 + tol && (!matches!(self.shape, PadShape::Poly(_)) || self.shape.contains(dx, dy, -tol))
    }

    /// The box round the pad's copper on the board: its low and high corner.
    pub fn bounds(&self) -> (Point, Point) {
        let (lo, hi) = self.shape.bounds();
        (Point::new(self.pos.x + lo.x, self.pos.y + lo.y), Point::new(self.pos.x + hi.x, self.pos.y + hi.y))
    }

    /// The radius the copper keeps clear round the pad's centre, beyond the usual clearance: half the mask opening of a fiducial
    /// (with 0.1 mm to spare for the mask's registration), or 0.
    pub fn keep_clear(&self) -> f64 {
        if self.mask_open > 0.0 { self.mask_open / 2.0 + 0.1 } else { 0.0 }
    }
}

/// A placed footprint instance; its pads and silkscreen live in `Board::pads` / `Board::silk`
/// tagged with the same `refdes`.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Part {
    pub refdes: String,
    pub value: String,
    pub footprint: String,
    pub pos: Point,
    /// Quarter turns counter-clockwise (0..=3), as seen from the top.
    pub rot: u8,
    /// Mounted on the top or the bottom of the board. A bottom part is mirrored left-to-right
    /// (the board is turned over about its vertical axis).
    #[serde(default = "default_top")]
    pub side: Side,
}

fn default_top() -> Side {
    Side::Top
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Via {
    pub pos: Point,
    pub diameter: f64,
    pub drill: f64,
    /// The net the via was placed for (empty: it takes the net of what it touches). A via of a net in empty board is something to
    /// connect to (an airwire), and joins a pour of that net.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub net: String,
}

/// Non-plated hole: a mounting screw hole, or a locating peg hole that belongs to a part (`refdes` set).
/// With `slot` > `drill` it is a slot (a routed hole, `slot` long and `drill` wide), along x or, with `slot_v`, along y.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Hole {
    pub pos: Point,
    pub drill: f64,
    #[serde(default)]
    pub slot: f64,
    #[serde(default)]
    pub slot_v: bool,
    /// Owning part (empty for a loose hole). A part's holes follow it when it moves or turns.
    #[serde(default)]
    pub refdes: String,
}

impl Hole {
    pub fn new(pos: Point, drill: f64) -> Self {
        Self { pos, drill, slot: 0.0, slot_v: false, refdes: String::new() }
    }

    pub fn is_slot(&self) -> bool {
        self.slot > self.drill + 1e-9
    }

    /// The two ends of the slot's centre line (both the centre for a round hole).
    pub fn ends(&self) -> (Point, Point) {
        slot_ends(self.pos, self.drill, self.slot, self.slot_v)
    }
}

/// Centres of the two round ends of a slot `slot` long and `drill` wide at `pos` (both `pos` when it is round).
pub fn slot_ends(pos: Point, drill: f64, slot: f64, vertical: bool) -> (Point, Point) {
    let half = ((slot - drill) / 2.0).max(0.0);
    if vertical { (Point::new(pos.x, pos.y - half), Point::new(pos.x, pos.y + half)) } else { (Point::new(pos.x - half, pos.y), Point::new(pos.x + half, pos.y)) }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SilkLine {
    pub side: Side,
    pub a: Point,
    pub b: Point,
    pub width: f64,
    #[serde(default)]
    pub refdes: String,
}

/// Silkscreen text. Texts with a `refdes` belong to a part (generated, moves with it).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SilkText {
    pub side: Side,
    /// Centre of the text.
    pub pos: Point,
    pub height: f64,
    pub text: String,
    #[serde(default)]
    pub refdes: String,
    /// Quarter turns, counted the way a part's `rot` is (0 reads left to right).
    #[serde(default)]
    pub rot: u8,
    /// A code made of the text, or a picture (`silkart`); `None`: letters.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub art: Option<Art>,
    /// Print what a code or a picture leaves open, and leave the rest open (a code on a board with black silk).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub invert: bool,
    /// Letters in bare copper instead of silk (`silkart::sync_copper_texts` keeps the pads that draw them).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub copper: bool,
}

/// What a silk text is besides letters.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Art {
    Qr,
    /// Code 128.
    Barcode,
    /// Cells from the top left, row by row, as run lengths: the first is not printed, the next is, and so on. (The text is the file's name.)
    Picture { cols: usize, rows: usize, runs: String },
}

impl SilkText {
    /// Width and height of the box round the text as it stands (swapped on a quarter turn).
    pub fn size(&self) -> (f64, f64) {
        if let Some((w, h)) = self.art_size() {
            return if self.rot % 2 == 1 { (h, w) } else { (w, h) };
        }
        let w = crate::strokefont::text_width(&self.text, self.height);
        if self.rot % 2 == 1 { (self.height, w) } else { (w, self.height) }
    }

    /// How thick the strokes of the text are printed (mm): 0.15 of the height, never thinner than 0.12 mm nor than `min` (the
    /// fab's thinnest silk line, `Rules::min_silk_width`).
    pub fn stroke_width(&self, min: f64) -> f64 {
        (self.height * 0.15).max(0.12).max(min)
    }

    /// The strokes of the text, turned and (on the bottom) mirrored, relative to `pos`.
    pub fn strokes(&self) -> Vec<[Point; 2]> {
        if self.art.is_some() {
            return vec![];
        }
        let rot = |p: Point| crate::parts::rotate(p, self.rot);
        crate::strokefont::text_strokes(&self.text, self.height, self.side == Side::Bottom).into_iter().map(|[a, b]| [rot(a), rot(b)]).collect()
    }
}

fn default_zone_clearance() -> f64 {
    0.3
}

fn default_true() -> bool {
    true
}

fn default_thermal_gap() -> f64 {
    0.3
}

fn default_spoke() -> f64 {
    0.3
}

/// What a shape of a pour does to it: adds its area to the pour, or takes it away (a hole, a keep-out).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ShapeOp {
    #[default]
    Add,
    Sub,
}

/// One closed shape of a pour with what it does (the pour is all the shapes that add, minus all the shapes that take away).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ZoneShape {
    pub shape: crate::shape::Shape,
    #[serde(default)]
    pub op: ShapeOp,
}

/// A copper pour. It is output as a filled region with clear-polarity cut-outs around every item of another net, so it follows the
/// routing automatically. Its area is made of shapes (corners and arcs, kept so that they can be edited): the union of the shapes that
/// add, minus the union of those that take away. Files with an outline and holes are read as one shape that adds and shapes that take away.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(from = "ZoneFile")]
pub struct Zone {
    pub net: String,
    pub side: Side,
    pub shapes: Vec<ZoneShape>,
    pub clearance: f64,
    /// Connect through-hole pads of the zone's net with four spokes instead of solid copper.
    pub thermal: bool,
    /// The same for the pads of small chips (0805 and smaller): both pads warm up alike in the oven (`drc::tombstone_checks`), and a
    /// soldering iron gets them hot. On for a new pour; a file without it keeps the solid copper it was made with.
    pub thermal_small: bool,
    pub thermal_gap: f64,
    pub spoke_width: f64,
    /// Not used any more: the pieces of a pour that touch no pad, via or track of its net (islands) are always left out. Kept so that the
    /// files read and write as before.
    pub remove_islands: bool,
}

/// What a file holds for a pour: the shapes, or (older files) one outline and its holes.
#[derive(Deserialize)]
struct ZoneFile {
    net: String,
    side: Side,
    #[serde(default)]
    polygon: Vec<Point>,
    #[serde(default)]
    holes: Vec<Vec<Point>>,
    #[serde(default)]
    shapes: Vec<ZoneShape>,
    #[serde(default = "default_zone_clearance")]
    clearance: f64,
    #[serde(default = "default_true")]
    thermal: bool,
    #[serde(default)]
    thermal_small: bool,
    #[serde(default = "default_thermal_gap")]
    thermal_gap: f64,
    #[serde(default = "default_spoke")]
    spoke_width: f64,
    #[serde(default)]
    remove_islands: bool,
}

impl From<ZoneFile> for Zone {
    fn from(f: ZoneFile) -> Zone {
        let mut shapes = f.shapes;
        if shapes.is_empty() && f.polygon.len() >= 3 {
            shapes.push(ZoneShape { shape: crate::shape::Shape::from_points(&f.polygon), op: ShapeOp::Add });
            shapes.extend(f.holes.iter().filter(|h| h.len() >= 3).map(|h| ZoneShape { shape: crate::shape::Shape::from_points(h), op: ShapeOp::Sub }));
        }
        Zone { net: f.net, side: f.side, shapes, clearance: f.clearance, thermal: f.thermal, thermal_small: f.thermal_small, thermal_gap: f.thermal_gap, spoke_width: f.spoke_width, remove_islands: f.remove_islands }
    }
}

impl Zone {
    /// A pour with one outline of straight lines.
    pub fn new(net: &str, side: Side, polygon: Vec<Point>) -> Self {
        Self::from_shape(net, side, crate::shape::Shape::from_points(&polygon))
    }

    /// A pour with one shape (corners and arcs).
    pub fn from_shape(net: &str, side: Side, shape: crate::shape::Shape) -> Self {
        Self {
            net: net.to_string(),
            side,
            shapes: vec![ZoneShape { shape, op: ShapeOp::Add }],
            clearance: default_zone_clearance(),
            thermal: true,
            thermal_small: true,
            thermal_gap: default_thermal_gap(),
            spoke_width: default_spoke(),
            remove_islands: false,
        }
    }

    /// The area of the pour: the shapes that add, joined, minus the shapes that take away. Several pieces when the shapes are apart;
    /// a piece has its own holes.
    pub fn region(&self) -> Vec<crate::zonefill::FillShape> {
        crate::zonefill::zone_region(self)
    }

    /// True when `p` is in the copper area of the pour (inside a piece and in none of its holes).
    pub fn contains(&self, p: Point) -> bool {
        self.region().iter().any(|s| crate::geom::inside_polygon(&s.outer, p) && !s.holes.iter().any(|h| crate::geom::inside_polygon(h, p)))
    }

    /// The box round the shapes that add: (low corner, high corner).
    pub fn bounds(&self) -> Option<(Point, Point)> {
        let mut out: Option<(Point, Point)> = None;
        for z in self.shapes.iter().filter(|z| z.op == ShapeOp::Add) {
            if let Some((lo, hi)) = z.shape.bounds() {
                out = Some(match out {
                    None => (lo, hi),
                    Some((a, b)) => (Point::new(a.x.min(lo.x), a.y.min(lo.y)), Point::new(b.x.max(hi.x), b.y.max(hi.y))),
                });
            }
        }
        out
    }

    /// Is `p` covered by the pour, going by the shapes alone (inside a shape that adds, in none that takes away)? Cheaper than
    /// [`Zone::contains`], which joins the shapes; for the pointer, not for the copper.
    pub fn covers(&self, p: Point) -> bool {
        let inside = |zs: &ZoneShape| crate::geom::inside_polygon(&zs.shape.flatten(), p);
        self.shapes.iter().any(|zs| zs.op == ShapeOp::Add && inside(zs)) && !self.shapes.iter().any(|zs| zs.op == ShapeOp::Sub && inside(zs))
    }

    /// The first shape that adds, as a polygon (for what only needs one outline to look at; empty when there is none).
    pub fn outline(&self) -> Vec<Point> {
        self.shapes.iter().find(|z| z.op == ShapeOp::Add).map(|z| z.shape.flatten()).unwrap_or_default()
    }

    /// Does the pour have an area (a shape that adds, of three or more corners)?
    pub fn has_area(&self) -> bool {
        self.shapes.iter().any(|z| z.op == ShapeOp::Add && z.shape.verts.len() >= 2 && z.shape.flatten().len() >= 3)
    }

    /// Move the pour by `d` (every shape).
    pub fn translate(&mut self, d: Point) {
        for z in &mut self.shapes {
            z.shape = z.shape.moved(d);
        }
    }

    /// The shapes that take away, as polygons (holes and keep-outs).
    pub fn holes(&self) -> Vec<Vec<Point>> {
        self.shapes.iter().filter(|z| z.op == ShapeOp::Sub).map(|z| z.shape.flatten()).collect()
    }

    /// Make the pour one outline of straight lines (what the shapes were is gone).
    pub fn set_outline(&mut self, polygon: &[Point]) {
        self.shapes = vec![ZoneShape { shape: crate::shape::Shape::from_points(polygon), op: ShapeOp::Add }];
    }

    /// Take away a hole polygon (a shape of straight lines).
    pub fn add_hole(&mut self, polygon: &[Point]) {
        self.shapes.push(ZoneShape { shape: crate::shape::Shape::from_points(polygon), op: ShapeOp::Sub });
    }
}

fn is_default_stackup(s: &crate::impedance::Stackup) -> bool {
    *s == crate::impedance::Stackup::default()
}

/// How far the copper of two net classes stays apart (mm), by the names of the classes (in any order; the same name twice: between
/// two nets of that class). It takes the place of what the two classes ask for themselves, wider or narrower: a high-voltage class
/// can keep 3 mm from the logic and 0.5 mm between its own nets. Never below `Rules::min_clearance`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ClassGap {
    pub a: String,
    pub b: String,
    pub clearance: f64,
}

/// A group of nets that share their own routing rules: a power class is routed wide and with room around it, a signal class thin. The
/// values are what the nets are routed with and what the DRC asks of the copper around them (the board's `Rules` stay the floor).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct NetClass {
    pub name: String,
    pub nets: Vec<String>,
    /// Width (mm) the tracks of these nets are drawn with.
    pub track_width: f64,
    /// Distance (mm) other copper keeps from the copper of these nets (never below `Rules::min_clearance`).
    pub clearance: f64,
    pub via_diameter: f64,
    pub via_drill: f64,
    /// The impedance (Ω, single-ended) the tracks of these nets are meant to have: the width follows from the layer stack (`Board.stackup`).
    pub impedance: Option<f64>,
    /// How the finish (rounded corners, tapers, round notches) differs for these nets from the board's settings.
    #[serde(skip_serializing_if = "crate::smooth::FinishOverride::is_default")]
    pub finish: crate::smooth::FinishOverride,
    /// What the nets are for: it decides the order the router takes them in, and a sensing line gets no vias.
    #[serde(skip_serializing_if = "Role::is_none")]
    pub role: Role,
    /// The place in the order of routing (small first, 0 to 9) when the table says so; None: the role decides (`route_order`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub order: Option<u8>,
    /// Vias: Some(true) none are used, Some(false) they are allowed, None: the role decides (a sensing line gets none; `forbids_vias`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub no_vias: Option<bool>,
    /// The layers the tracks of these nets may use when the table says so (empty: any). The router keeps to them and the check finds
    /// copper of these nets on the others.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub layers: Vec<Side>,
    /// The most track (mm) a net of the class may have in all (0: no limit); the check finds a net with more.
    #[serde(skip_serializing_if = "is_zero")]
    pub max_length: f64,
    /// The most vias a net of the class may have (0: no limit); the check finds a net with more.
    #[serde(skip_serializing_if = "is_zero_u32")]
    pub max_vias: u32,
    /// The most track (mm) of a net that is thinner than the class's width (necked-down stretches, say the escape from a fine-pitch part)
    /// (0: no limit); the check finds a net with more. Stretches kept thin by `width_exceptions` count too.
    #[serde(skip_serializing_if = "is_zero")]
    pub max_neck: f64,
    /// Stretches of track that keep their own width, though the class asks for another (a thin stretch into the pins of a fine-pitch part, say).
    /// The slider of the net's width, "recommended width", the current check and the impedance check leave them alone.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub width_exceptions: Vec<WidthException>,
    /// The rise time (ns) of the edges that drive these nets (the driver's datasheet): the check of which tracks act as transmission
    /// lines (`tline`) compares the delay of a net's longest way with it. None: a rule of thumb for a signal net (`tline::DEFAULT_RISE_NS`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rise_ns: Option<f64>,
}

/// A stretch of track of one net that keeps its own width: the tracks that lie along the segment `a`–`b`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WidthException {
    pub net: String,
    pub a: Point,
    pub b: Point,
    pub width: f64,
}

impl WidthException {
    /// Does the track lie along this stretch (both ends on the segment, within 0.05 mm)?
    pub fn covers(&self, t: &Track) -> bool {
        let near = |p: Point| {
            let (dx, dy) = (self.b.x - self.a.x, self.b.y - self.a.y);
            let l2 = dx * dx + dy * dy;
            let s = if l2 < 1e-18 { 0.0 } else { (((p.x - self.a.x) * dx + (p.y - self.a.y) * dy) / l2).clamp(0.0, 1.0) };
            p.dist(Point::new(self.a.x + s * dx, self.a.y + s * dy)) <= 0.05
        };
        near(t.a) && near(t.b)
    }
}

fn is_zero_u32(v: &u32) -> bool {
    *v == 0
}

fn is_zero(v: &f64) -> bool {
    *v == 0.0
}

impl NetClass {
    /// The place of these nets in the order of routing: what the table asked for, else the role's (a net of no role that is wide goes
    /// with the big currents, so it takes the power place).
    pub fn route_order(&self) -> u8 {
        self.order.unwrap_or(if self.role == Role::None { Role::Power.priority() } else { self.role.priority() })
    }

    /// Whether the router may not use a via for these nets: what the table asked for, else the role's (a sensing line stays on the
    /// layer of its pads).
    pub fn forbids_vias(&self) -> bool {
        self.no_vias.unwrap_or(self.role == Role::Sense)
    }

    /// Does the class ask the router for anything that is not plain (so that its nets are routed on their own, in their place)?
    pub fn is_special(&self) -> bool {
        self.role != Role::None || self.order.is_some() || self.no_vias.is_some() || !self.layers.is_empty()
    }
}

/// The width (mm) of the wire between two parts on one net (from the schematic's table of requirements): the router makes this
/// connection first, with this width, and the rest of the net after it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LinkWidth {
    pub net: String,
    pub a: String,
    pub b: String,
    pub width: f64,
}

/// What a net is for (`docs/routing-guidelines.md`, "役割とルール"). The router takes the nets in the order of the roles: a big current
/// first, then the switching nodes, the sensing lines, the analog signals, the logic, and the nets of no role after them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    #[default]
    None,
    /// A big current (a load, a motor, the main path of a supply).
    Power,
    /// A switching node, a gate drive, a clock: short, and first, so that the loop is small.
    Switching,
    /// A high-impedance or a Kelvin sensing line: short, on the layer of its pads, no vias.
    Sense,
    Analog,
    Logic,
}

impl Role {
    pub fn is_none(&self) -> bool {
        *self == Role::None
    }

    /// The place in the order of routing (small first). A net of no role comes after them all.
    pub fn priority(self) -> u8 {
        match self {
            Role::Power => 0,
            Role::Switching => 1,
            Role::Sense => 2,
            Role::Analog => 3,
            Role::Logic => 4,
            Role::None => 5,
        }
    }

    /// The word for the command line and the files.
    pub fn name(self) -> &'static str {
        match self {
            Role::None => "none",
            Role::Power => "power",
            Role::Switching => "switching",
            Role::Sense => "sense",
            Role::Analog => "analog",
            Role::Logic => "logic",
        }
    }

    pub fn parse(s: &str) -> Option<Role> {
        [Role::None, Role::Power, Role::Switching, Role::Sense, Role::Analog, Role::Logic].into_iter().find(|r| r.name() == s.to_ascii_lowercase())
    }

    /// The name shown in the window.
    pub fn label(self) -> &'static str {
        match self {
            Role::None => "なし",
            Role::Power => "大電流",
            Role::Switching => "スイッチングノード",
            Role::Sense => "検出 (ビアなし)",
            Role::Analog => "アナログ信号",
            Role::Logic => "ロジック",
        }
    }
}

impl NetClass {
    /// Does the class limit the copper of its nets (the length, the vias, the necked-down track)? The requirements check then looks at the copper.
    pub fn limits_copper(&self) -> bool {
        self.max_length > 0.0 || self.max_vias > 0 || self.max_neck > 0.0
    }
}

impl Default for NetClass {
    fn default() -> Self {
        Self { name: String::new(), nets: vec![], track_width: 0.25, clearance: 0.15, via_diameter: 0.6, via_drill: 0.3, impedance: None, finish: Default::default(), role: Role::None, order: None, no_vias: None, layers: vec![], max_length: 0.0, max_vias: 0, max_neck: 0.0, width_exceptions: vec![], rise_ns: None }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Rules {
    pub min_track_width: f64,
    pub min_clearance: f64,
    /// Minimum copper-to-board-edge distance.
    pub edge_clearance: f64,
    pub min_drill: f64,
    pub min_annular_ring: f64,
    /// The board left between two holes, wall to wall (mm): between two vias, and where one of them is a component's or a screw hole.
    pub via_hole_gap: f64,
    pub pad_hole_gap: f64,
    pub mask_expansion: f64,
    pub outline_width: f64,
    /// The thinnest silk line the fab prints (mm): silk lines, and the strokes of texts, are never drawn thinner.
    pub min_silk_width: f64,
    /// The smallest silk text the fab prints legibly (mm, the height of the letters).
    pub min_silk_text: f64,
    /// The stencil for the solder paste (`paste.rs`): how much smaller than the copper its openings are (mm on each side), how much
    /// of a heat pad is covered (%), and how thick the steel is (mm).
    pub paste_shrink: f64,
    pub paste_cover: f64,
    pub stencil_thickness: f64,
}

impl Default for Rules {
    fn default() -> Self {
        // Conservative values that most low-cost 2-layer fabs accept.
        Self {
            min_track_width: 0.15,
            min_clearance: 0.15,
            edge_clearance: 0.3,
            min_drill: 0.3,
            min_annular_ring: 0.13,
            via_hole_gap: 0.28,
            pad_hole_gap: 0.45,
            mask_expansion: 0.05,
            outline_width: 0.1,
            min_silk_width: crate::drc::MIN_SILK_WIDTH,
            min_silk_text: crate::drc::MIN_SILK_TEXT_HEIGHT,
            paste_shrink: 0.0,
            paste_cover: 65.0,
            stencil_thickness: 0.12,
        }
    }
}

/// Who makes a part, the maker's own number for it, and the columns of the person's own in the bill of materials.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct MakerPart {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub maker: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub number: String,
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub fields: std::collections::BTreeMap<String, String>,
}

impl MakerPart {
    pub fn is_named(&self) -> bool {
        !self.maker.is_empty() || !self.number.is_empty()
    }
}

/// A polygon of finished copper (see [`Board::pour_cuts`]) and its net.
#[derive(Clone, Debug, PartialEq)]
pub struct PourCut {
    pub side: Side,
    pub outline: Vec<Point>,
    pub net: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Board {
    pub name: String,
    /// Closed polygon (last point implicitly connects to first).
    pub outline: Vec<Point>,
    pub tracks: Vec<Track>,
    pub pads: Vec<Pad>,
    pub vias: Vec<Via>,
    pub holes: Vec<Hole>,
    pub silk: Vec<SilkLine>,
    #[serde(default)]
    pub parts: Vec<Part>,
    #[serde(default)]
    pub texts: Vec<SilkText>,
    #[serde(default)]
    pub zones: Vec<Zone>,
    /// User-defined footprints used by this board (embedded so the file is self-contained).
    #[serde(default)]
    pub footprints: Vec<crate::footprints::Footprint>,
    /// The 3D body of footprints that have one (from the maker's STEP file), by footprint name.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub models3d: std::collections::BTreeMap<String, crate::mesh::Mesh3d>,
    /// Where those meshes came from (the maker's STEP on this computer), by footprint name: the board's STEP keeps their curved faces.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub models3d_src: std::collections::BTreeMap<String, crate::mesh::ModelSource>,
    /// The case read from its STEP file and where it stands round the board (the 3D view draws it, `case_model::collisions` checks it).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub case3d: Option<crate::case_model::CaseModel>,
    /// Footprints (name -> part name) of library parts whose land pattern is an estimate, not read from the data sheet.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub land_unverified: std::collections::BTreeMap<String, String>,
    /// Current (A) each net is meant to carry, set by the user: the track widths are checked against it.
    #[serde(default)]
    pub net_currents: std::collections::BTreeMap<String, f64>,
    /// Routing rules shared by groups of nets (the first class that lists a net is the one that counts).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub net_classes: Vec<NetClass>,
    /// The clearance between two net classes, for the pairs that have one of their own ([`Board::clearance_between`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub class_gaps: Vec<ClassGap>,
    /// Parts that belong close together, and the distances to keep, taken from the schematic's table of requirements (`requirements::check` checks them).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub place_groups: Vec<design_spec::PlaceGroup>,
    /// Wires between two parts that have a width of their own.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub link_widths: Vec<LinkWidth>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub keep_apart: Vec<design_spec::KeepApart>,
    /// Which IC each bypass capacitor serves, as the table of requirements says (the placement and `requirements::check` use it).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bypass: Vec<design_spec::Bypass>,
    /// The findings of the table's check that the designer accepted, each with the reason (`requirements::check` lists them apart).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub waivers: Vec<design_spec::Waiver>,
    /// Findings of the DRC and of the check before ordering that the designer accepted, each with the reason (`drc::split_accepted`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub accepted: Vec<crate::drc::Accepted>,
    /// Review notes (付箋) on the board, in mm (`design_spec::Note`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<design_spec::Note>,
    /// Limits on the copper of a connection from the table of requirements (`requirements::check` measures them).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub measures: Vec<design_spec::Measure>,
    /// What the impedance of a track depends on besides its width (not written when it is the default).
    #[serde(default, skip_serializing_if = "is_default_stackup")]
    pub stackup: crate::impedance::Stackup,
    /// The layer stack layer by layer (copper, planes, cores and prepregs: `layerstack`); `None` for the simple `stackup`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer_stack: Option<crate::layerstack::LayerStack>,
    /// Parts (by reference designator) that were fixed in place: the editor does not move, turn or flip them.
    #[serde(default)]
    pub locked_parts: Vec<String>,
    /// Number of inner copper layers (0 = a two-layer board). The copper layers are
    /// `Top`, `Inner(1)` .. `Inner(inner_layers)`, `Bottom`.
    #[serde(default)]
    pub inner_layers: u8,
    /// Differential pairs: two nets routed side by side with the same length.
    #[serde(default)]
    pub diff_pairs: Vec<crate::diffpair::DiffPair>,
    /// Finishing of the copper (rounded corners, teardrops ...) applied when the board is shown and made, not to the tracks.
    #[serde(default)]
    pub finish: crate::smooth::Finish,
    /// Nets whose tracks the finishing leaves as they are: only read from old files ([`Board::migrate_finish_exclude`] turns them into net classes).
    #[serde(default, skip_serializing)]
    pub finish_exclude: Vec<String>,
    /// Shop part numbers of library parts (reference designator -> shop id -> number), taken from the schematic on import.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub part_shops: std::collections::BTreeMap<String, std::collections::BTreeMap<String, String>>,
    /// The maker and the maker's part number of the parts that have one, taken from the schematic on import.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub part_mpn: std::collections::BTreeMap<String, MakerPart>,
    /// Parts that are not fitted (the schematic's `dnp`, taken on import): their pads are on the board, but they are in no list of
    /// things to buy or to place, get no solder paste and have no body in the 3D view.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unfitted: Vec<String>,
    /// Parts whose pads get no solder paste though they are fitted (soldered by hand afterwards, a card edge).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub no_paste: Vec<String>,
    /// The schematic sheet each part was drawn on (reference designator -> sheet name), taken on import; empty for a one-sheet circuit.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub part_sheets: std::collections::BTreeMap<String, String>,
    /// Which pins of a part may trade nets (alike gates, alike inputs), taken from the library part on import.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub swap_specs: std::collections::BTreeMap<String, crate::swap::SwapSpec>,
    /// Pins that were traded (`swap`): reference designator -> pad pin -> the schematic pin whose net the pad carries.
    /// A new import of the schematic keeps the trade.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub pin_map: std::collections::BTreeMap<String, std::collections::BTreeMap<String, String>>,
    /// Where the user moved a part's silkscreen designator to: reference designator -> offset (mm) from the automatic spot.
    /// The text follows its part and keeps the offset; an entry is removed when the text is put back.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub label_offsets: std::collections::BTreeMap<String, Point>,
    /// Parts whose silkscreen designator is not printed (the user hid it: no room, or the board is for a case).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hidden_labels: Vec<String>,
    /// Modules mounted in pin sockets (female headers) soldered to the board, not soldered themselves (`assembly::socket_rows`: a
    /// footprint named for its two rows, PICO2_DIP40). The sockets are bought with them and lift them in the 3D view.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub socketed: Vec<String>,
    /// Dimensions kept on the board (a drawing layer: the editor, the DXF and the SVG show them; the Gerber files do not).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub dimensions: Vec<crate::dimension::Dimension>,
    /// Keep-out areas: no tracks / vias / pours / parts inside (`keepout.rs`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub keepouts: Vec<crate::keepout::Keepout>,
    /// Several boards in one sheet for the order (`panel.rs`); the board here stays one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub panel: Option<crate::panel::PanelSpec>,
    /// The finish's copper polygons (teardrops, fillets, filled notches: `smooth::finished` puts them on the board it makes),
    /// which the pours of other nets keep their clearance from. Not saved: worked out again from the tracks.
    #[serde(skip)]
    pub pour_cuts: Vec<PourCut>,
    pub rules: Rules,
}

/// The shape [`Board::round_smd_pads`] gives `p`, or `None` when it is left as it is.
fn rounded(p: &Pad, ratio: Option<f64>) -> Option<PadShape> {
    if p.mask_open != 0.0 {
        return None;
    }
    // a through-hole square (pin 1): only the default's small corners
    if p.drill.is_some() {
        let new = match (p.shape, ratio) {
            (PadShape::Rect { w, h }, None) => PadShape::tht_round(w, h),
            _ => return None,
        };
        return (new != p.shape).then_some(new);
    }
    let new = match (p.shape, ratio) {
        (PadShape::Rect { w, h }, Some(r)) => PadShape::RoundRect { w, h, r: r.clamp(0.0, 0.5) },
        (PadShape::Rect { w, h }, None) => PadShape::default_round(w, h),
        (PadShape::RoundRect { w, h, r }, None) if r == ROUNDRECT_DEFAULT => PadShape::default_round(w, h),
        _ => return None,
    };
    (new != p.shape).then_some(new)
}

impl Board {
    /// Gives the sharp rectangular surface-mount pads rounded corners and returns how many changed: `ratio` x the shorter side
    /// (0..=0.5), or with `None` the default ([`PadShape::default_round`]: 25 %, at most 0.25 mm). The default also brings
    /// pads rounded by the default before it had the 0.25 mm limit (a ratio of exactly 0.25 on a pad wider than 1 mm) down to
    /// it. Pads with a hole (the square one marks pin 1) and fiducials are kept.
    pub fn round_smd_pads(&mut self, ratio: Option<f64>) -> usize {
        let mut n = 0;
        for p in self.pads.iter_mut() {
            if let Some(new) = rounded(p, ratio) {
                p.shape = new;
                n += 1;
            }
        }
        n
    }

    /// How many pads [`Board::round_smd_pads`] with the default would change.
    pub fn pads_to_round(&self) -> usize {
        self.pads.iter().filter(|p| rounded(p, None).is_some()).count()
    }

    /// Whether the part's place is left empty when the board is built (`unfitted`).
    pub fn is_unfitted(&self, refdes: &str) -> bool {
        self.unfitted.iter().any(|r| r == refdes)
    }

    /// All copper layers from the top face to the bottom face.
    pub fn copper_layers(&self) -> Vec<Side> {
        let mut v = vec![Side::Top];
        v.extend((1..=self.inner_layers).map(Side::Inner));
        v.push(Side::Bottom);
        v
    }

    /// Old files kept the nets that are not finished in a list of their own; now a net class says it. Each such net gets the "all off" setting
    /// in its class (a class of its own named after the net if it has none, with the width of its tracks).
    pub fn migrate_finish_exclude(&mut self) {
        for net in std::mem::take(&mut self.finish_exclude) {
            if self.class_of(&net).is_none() {
                let conn = crate::drc::connectivity(self);
                let width = self.tracks.iter().enumerate().filter(|(i, _)| conn.track_net(*i) == Some(net.as_str())).map(|(_, t)| t.width).fold(0.0, f64::max);
                let width = if width > 0.0 { width } else { NetClass::default().track_width };
                self.net_classes.push(NetClass { name: net.clone(), nets: vec![net.clone()], track_width: width, clearance: self.rules.min_clearance, ..Default::default() });
            }
            if let Some(c) = self.net_classes.iter_mut().find(|c| c.nets.contains(&net)) {
                c.finish = crate::smooth::FinishOverride::off();
            }
        }
    }

    /// The net class that lists `net`, if any.
    pub fn class_of(&self, net: &str) -> Option<&NetClass> {
        if net.is_empty() {
            return None;
        }
        self.net_classes.iter().find(|c| c.nets.iter().any(|n| n == net))
    }

    /// How far copper of net `a` and copper of net `b` must stay apart: what the table of pairs says for their classes
    /// (`class_gaps`), else the board's rule, or more when the class of either asks for it.
    pub fn clearance_between(&self, a: Option<&str>, b: Option<&str>) -> f64 {
        if self.net_classes.is_empty() {
            return self.rules.min_clearance;
        }
        let of = |n: Option<&str>| n.and_then(|n| self.class_of(n));
        let (a, b) = (of(a), of(b));
        if let (Some(a), Some(b)) = (a, b)
            && let Some(gap) = self.class_gap(&a.name, &b.name)
        {
            return gap;
        }
        let own = |c: Option<&NetClass>| c.map_or(0.0, |c| c.clearance);
        self.rules.min_clearance.max(own(a)).max(own(b))
    }

    /// What the table of pairs says for the classes named `a` and `b` (never below the board's rule); `None` when it has no such pair.
    pub fn class_gap(&self, a: &str, b: &str) -> Option<f64> {
        self.class_gaps.iter().find(|g| (g.a == a && g.b == b) || (g.a == b && g.b == a)).map(|g| g.clearance.max(self.rules.min_clearance))
    }

    /// The class named `name` as the router is told of it: only when the table of pairs has it.
    pub fn paired_class(&self, name: &str) -> Option<String> {
        self.class_gaps.iter().any(|g| g.a == name || g.b == name).then(|| name.to_string())
    }

    /// Puts the pair of classes in the table, or changes it; `None` takes it out (the classes' own clearances count again).
    pub fn set_class_gap(&mut self, a: &str, b: &str, clearance: Option<f64>) {
        self.class_gaps.retain(|g| !((g.a == a && g.b == b) || (g.a == b && g.b == a)));
        if let Some(clearance) = clearance {
            self.class_gaps.push(ClassGap { a: a.into(), b: b.into(), clearance });
        }
    }

    /// A board with only the rules, the classes and the table of pairs of this one: for asking [`Board::clearance_between`] later.
    pub fn rules_only(&self) -> Board {
        Board { rules: self.rules.clone(), net_classes: self.net_classes.clone(), class_gaps: self.class_gaps.clone(), ..Board::new("", 1.0, 1.0) }
    }

    /// The largest clearance anything on the board asks for (what a search for "too close" has to look out to).
    pub fn max_clearance(&self) -> f64 {
        let m = self.net_classes.iter().filter(|c| !c.nets.is_empty()).fold(self.rules.min_clearance, |m, c| m.max(c.clearance));
        let used = |n: &str| self.net_classes.iter().any(|c| c.name == n && !c.nets.is_empty());
        self.class_gaps.iter().filter(|g| used(&g.a) && used(&g.b)).fold(m, |m, g| m.max(g.clearance))
    }

    pub fn is_locked(&self, refdes: &str) -> bool {
        self.locked_parts.iter().any(|r| r == refdes)
    }

    pub fn new(name: &str, width: f64, height: f64) -> Self {
        Self {
            name: name.to_string(),
            outline: vec![
                Point::new(0.0, 0.0),
                Point::new(width, 0.0),
                Point::new(width, height),
                Point::new(0.0, height),
            ],
            tracks: vec![],
            pads: vec![],
            vias: vec![],
            holes: vec![],
            silk: vec![],
            parts: vec![],
            texts: vec![],
            zones: vec![],
            footprints: vec![],
            models3d: Default::default(),
            models3d_src: Default::default(),
            case3d: None,
            land_unverified: Default::default(),
            net_currents: Default::default(),
            net_classes: vec![],
            class_gaps: vec![],
            place_groups: vec![],
            link_widths: vec![],
            keep_apart: vec![],
            bypass: vec![],
            waivers: vec![],
            accepted: vec![],
            notes: vec![],
            measures: vec![],
            stackup: Default::default(),
            layer_stack: None,
            locked_parts: vec![],
            inner_layers: 0,
            diff_pairs: vec![],
            finish: Default::default(),
            finish_exclude: vec![],
            part_shops: Default::default(),
            part_mpn: Default::default(),
            unfitted: vec![],
            no_paste: vec![],
            swap_specs: Default::default(),
            part_sheets: Default::default(),
            pin_map: Default::default(),
            label_offsets: Default::default(),
            panel: None,
            hidden_labels: vec![],
            socketed: vec![],
            dimensions: vec![],
            keepouts: vec![],
            pour_cuts: vec![],
            rules: Rules::default(),
        }
    }

    /// Replace the outline by an axis-aligned rectangle.
    pub fn set_rect_outline(&mut self, x0: f64, y0: f64, x1: f64, y1: f64) {
        self.outline = vec![Point::new(x0, y0), Point::new(x1, y0), Point::new(x1, y1), Point::new(x0, y1)];
    }

    /// Moves pour `i` to the front (drawn last, so it wins where pours of other nets overlap) or to the back.
    /// Returns its new index.
    pub fn move_zone(&mut self, i: usize, to_front: bool) -> usize {
        if i >= self.zones.len() {
            return i;
        }
        let z = self.zones.remove(i);
        if to_front {
            self.zones.push(z);
            self.zones.len() - 1
        } else {
            self.zones.insert(0, z);
            0
        }
    }

    pub fn bounds(&self) -> Option<(Point, Point)> {
        let mut it = self.outline.iter();
        let first = *it.next()?;
        let (mut lo, mut hi) = (first, first);
        for p in it {
            lo.x = lo.x.min(p.x);
            lo.y = lo.y.min(p.y);
            hi.x = hi.x.max(p.x);
            hi.y = hi.y.max(p.y);
        }
        Some((lo, hi))
    }
}
