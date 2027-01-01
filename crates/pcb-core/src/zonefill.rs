//! The copper of a pour as real geometry: the zone polygon, cut to the board outline, minus a clearance
//! around everything of another net (tracks, pads, vias), around mounting holes and along the board edge.
//! The result is a list of shapes (an outer contour and the holes in it), the same for the editor's picture
//! and the Gerber file, so what is drawn is what is made. Curves (round pads, track ends) are many short
//! straight pieces, fine enough that the error is a few micrometres.

use crate::drc::Connectivity;
use crate::geom::signed_area;
use crate::model::*;
use crate::shape::Shape;
use i_overlay::core::fill_rule::FillRule;
use i_overlay::core::overlay_rule::OverlayRule;
use i_overlay::float::single::SingleFloatOverlay;
use i_overlay::mesh::float::outline::offset::OutlineOffset;
use i_overlay::mesh::float::style::{LineJoin, OutlineStyle};
use i_triangle::float::triangulatable::Triangulatable;
use std::f64::consts::PI;

/// Largest distance (mm) between a true curve and the straight pieces that stand for it.
pub const CURVE_TOLERANCE: f64 = 0.003;

type Path = Vec<[f64; 2]>;

/// One piece of a pour: its outer contour and the holes inside it.
#[derive(Clone, Debug)]
pub struct FillShape {
    pub outer: Vec<Point>,
    pub holes: Vec<Vec<Point>>,
}

impl FillShape {
    /// The shape as triangles (holes left open), for drawing.
    pub fn triangles(&self) -> Vec<[Point; 3]> {
        let contours: Vec<Path> = std::iter::once(&self.outer).chain(self.holes.iter()).map(|c| c.iter().map(|p| [p.x, p.y]).collect()).collect();
        let t = contours.as_slice().triangulate().to_triangulation::<u32>();
        t.indices
            .as_chunks::<3>().0.iter()
            .map(|i| {
                let p = |k: u32| Point::new(t.points[k as usize][0], t.points[k as usize][1]);
                [p(i[0]), p(i[1]), p(i[2])]
            })
            .collect()
    }
}

/// The largest corner radius (mm) of the clearance round a rectangular pad: the pads' own limit
/// ([`ROUNDRECT_MAX_RADIUS`]), so the pour's corners round a pad look like the pad's.
pub const CLEARANCE_CORNER: f64 = ROUNDRECT_MAX_RADIUS;

/// How many straight pieces a full circle of radius `r` needs to stay within `CURVE_TOLERANCE`.
pub fn circle_steps(r: f64) -> usize {
    if r <= CURVE_TOLERANCE {
        return 8;
    }
    let step = 2.0 * (1.0 - CURVE_TOLERANCE / r).clamp(-1.0, 1.0).acos();
    ((2.0 * PI / step).ceil() as usize).clamp(16, 720)
}

pub(crate) fn circle(c: Point, r: f64) -> Path {
    let n = circle_steps(r);
    (0..n)
        .map(|k| {
            let a = 2.0 * PI * k as f64 / n as f64;
            [c.x + r * a.cos(), c.y + r * a.sin()]
        })
        .collect()
}

/// A line of round-ended thickness 2r (counter-clockwise).
pub(crate) fn capsule(a: Point, b: Point, r: f64) -> Path {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    if dx.hypot(dy) < 1e-9 {
        return circle(a, r);
    }
    let th = dy.atan2(dx);
    let half = (circle_steps(r) / 2).max(4);
    let mut out = Vec::with_capacity(2 * half + 2);
    for k in 0..=half {
        let t = th - PI / 2.0 + PI * k as f64 / half as f64;
        out.push([b.x + r * t.cos(), b.y + r * t.sin()]);
    }
    for k in 0..=half {
        let t = th + PI / 2.0 + PI * k as f64 / half as f64;
        out.push([a.x + r * t.cos(), a.y + r * t.sin()]);
    }
    out
}

/// A rectangle of half sizes `hw` x `hh` swept by a disc of radius `r` (counter-clockwise; 4 points when `r` is 0).
pub(crate) fn rounded_rect(c: Point, hw: f64, hh: f64, r: f64) -> Path {
    if r <= 1e-9 {
        return vec![[c.x - hw, c.y - hh], [c.x + hw, c.y - hh], [c.x + hw, c.y + hh], [c.x - hw, c.y + hh]];
    }
    let quarter = (circle_steps(r) / 4).max(2);
    let mut out = Vec::with_capacity(4 * (quarter + 1));
    for (q, (sx, sy)) in [(1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)].into_iter().enumerate() {
        let (cx, cy) = (c.x + sx * hw, c.y + sy * hh);
        for k in 0..=quarter {
            let t = PI / 2.0 * (q as f64 + k as f64 / quarter as f64);
            out.push([cx + r * t.cos(), cy + r * t.sin()]);
        }
    }
    out
}

/// A pad grown by `c` on every side.
pub(crate) fn pad_path(pos: Point, shape: PadShape, c: f64) -> Path {
    match shape {
        PadShape::Circle { d } => circle(pos, d / 2.0 + c),
        // the clearance round a rectangle: the rectangle grown by `c`, its corners rounded too (a sharp corner would keep √2
        // times the clearance there), at most by `CLEARANCE_CORNER` (the rectangle swept by a disc, radius r + c, looked too
        // round beside the pads' own corners; a smaller radius only keeps the pour a little further off)
        PadShape::Rect { .. } | PadShape::RoundRect { .. } => {
            let (w, h) = shape.size();
            let r = (shape.corner_radius() + c).min(CLEARANCE_CORNER.max(shape.corner_radius()));
            rounded_rect(pos, w / 2.0 + c - r, h / 2.0 + c - r, r)
        }
        PadShape::Oval { w, h } => {
            let r = w.min(h) / 2.0;
            let off = w.max(h) / 2.0 - r;
            let (a, b) = if w >= h { (Point::new(pos.x - off, pos.y), Point::new(pos.x + off, pos.y)) } else { (Point::new(pos.x, pos.y - off), Point::new(pos.x, pos.y + off)) };
            capsule(a, b, r + c)
        }
        PadShape::Poly(p) => p.grown(c).unwrap_or(p).at(pos).iter().map(|q| [q.x, q.y]).collect(),
    }
}

/// A polygon as a counter-clockwise path (the overlay engine wants one winding for everything it unions).
fn ccw(poly: &[Point]) -> Path {
    let mut p: Path = poly.iter().map(|p| [p.x, p.y]).collect();
    if signed_area(poly) < 0.0 {
        p.reverse();
    }
    p
}

fn to_points(path: &[[f64; 2]]) -> Vec<Point> {
    path.iter().map(|p| Point::new(p[0], p[1])).collect()
}

/// The copper of `zone` (without thermal spokes, which the Gerber writer adds).
pub fn zone_fill(board: &Board, zone: &Zone, conn: &Connectivity) -> Vec<FillShape> {
    let raws: Vec<Vec<FillShape>> = board.zones.iter().map(|z| if z.net == zone.net && z.side == zone.side { raw_fill(board, z, conn) } else { vec![] }).collect();
    fill_from(board, zone, conn, &raws)
}

/// [`zone_fill`] of `zone`, with the raw fills of all pours of its net and layer worked out already (`raws`, by zone index).
fn fill_from(board: &Board, zone: &Zone, conn: &Connectivity, raws: &[Vec<FillShape>]) -> Vec<FillShape> {
    let me = board.zones.iter().position(|z| std::ptr::eq(z, zone));
    let mut out = me.map_or_else(|| raw_fill(board, zone, conn), |i| raws[i].clone());
    if !zone.net.is_empty() {
        // Pours of the same net on the same layer that touch or overlap are one piece of copper: a pour beside another one is not an
        // island because the pad is in the other one.
        let mut all: Vec<FillShape> = out.clone();
        for (k, _) in board.zones.iter().enumerate().filter(|(_, o)| !std::ptr::eq(*o, zone) && o.side == zone.side && o.net == zone.net) {
            all.extend(raws[k].iter().cloned());
        }
        let joined = union(&all);
        out.retain(|shape| match inner_point(shape) {
            Some(p) => joined.iter().find(|j| inside_shape(j, p)).is_none_or(|j| touches_net(board, zone, conn, j)),
            None => true,
        });
    }
    out
}

/// The pieces of the pours that are dropped as islands (they touch nothing of their net), per layer and net: what the editor shows
/// faintly, so a shape that came to nothing can be seen.
pub fn dropped_islands(board: &Board, conn: &Connectivity) -> Vec<(Side, String, Vec<FillShape>)> {
    let mut out = vec![];
    for zone in board.zones.iter().filter(|z| !z.net.is_empty()) {
        let raws: Vec<Vec<FillShape>> = board.zones.iter().map(|z| if z.net == zone.net && z.side == zone.side { raw_fill(board, z, conn) } else { vec![] }).collect();
        let Some(me) = board.zones.iter().position(|z| std::ptr::eq(z, zone)) else { continue };
        let kept = fill_from(board, zone, conn, &raws);
        let gone: Vec<FillShape> = raws[me].iter().filter(|r| !kept.iter().any(|k| k.outer == r.outer)).cloned().collect();
        if !gone.is_empty() {
            out.push((zone.side, zone.net.clone(), gone));
        }
    }
    out
}

/// A point well inside a piece (the middle of its first triangle).
fn inner_point(shape: &FillShape) -> Option<Point> {
    let t = shape.triangles().into_iter().max_by(|a, b| signed_area(a).abs().total_cmp(&signed_area(b).abs()))?;
    Some(Point::new((t[0].x + t[1].x + t[2].x) / 3.0, (t[0].y + t[1].y + t[2].y) / 3.0))
}

fn inside_shape(shape: &FillShape, p: Point) -> bool {
    use crate::geom::inside_polygon;
    inside_polygon(&shape.outer, p) && !shape.holes.iter().any(|h| inside_polygon(h, p))
}

/// The area of a pour: the shapes that add, joined, minus the shapes that take away.
pub fn zone_region(zone: &Zone) -> Vec<FillShape> {
    let adds: Vec<FillShape> = zone
        .shapes
        .iter()
        .filter(|z| z.op == ShapeOp::Add)
        .map(|z| z.shape.flatten())
        .filter(|p| p.len() >= 3)
        .map(|outer| FillShape { outer, holes: vec![] })
        .collect();
    if adds.is_empty() {
        return vec![];
    }
    let pieces = union(&adds);
    let subs: Vec<Path> = zone.shapes.iter().filter(|z| z.op == ShapeOp::Sub).map(|z| z.shape.flatten()).filter(|p| p.len() >= 3).map(|p| ccw(&p)).collect();
    if subs.is_empty() {
        return pieces;
    }
    let mut out = vec![];
    for piece in pieces {
        let mut paths: Vec<Path> = vec![ccw(&piece.outer)];
        for h in &piece.holes {
            let mut hp = ccw(h);
            hp.reverse();
            paths.push(hp);
        }
        for shape in paths.overlay(&subs, OverlayRule::Difference, FillRule::NonZero) {
            let mut it = shape.into_iter();
            let Some(outer) = it.next() else { continue };
            let outer = to_points(&outer);
            if signed_area(&outer).abs() >= 1e-6 {
                out.push(FillShape { outer, holes: it.map(|h| to_points(&h)).collect() });
            }
        }
    }
    out
}

/// Join the pour `board.zones[idx]` with the pours of its net and layer that overlap or touch it, into one pour (its settings are
/// kept), and bake the result: the pour then holds the joined area as shapes of straight lines (a shape that adds for each piece, a
/// shape that takes away for each hole), with no arcs and no shape of its own left. Returns how many pours were absorbed and the new
/// index of the joined pour.
pub fn merge_zone_outline(board: &mut Board, idx: usize) -> (usize, usize) {
    let Some(z) = board.zones.get(idx) else { return (0, idx) };
    let (net, side) = (z.net.clone(), z.side);
    if net.is_empty() {
        return (0, idx);
    }
    let mut region = z.region();
    let mut absorbed: Vec<usize> = vec![];
    loop {
        let mut grew = false;
        for (k, o) in board.zones.iter().enumerate() {
            if k == idx || absorbed.contains(&k) || o.net != net || o.side != side {
                continue;
            }
            let other = o.region();
            let mut both = region.clone();
            both.extend(other.iter().cloned());
            let joined = union(&both);
            // they are one piece of copper when the join has fewer pieces than the two had
            if joined.len() < region.len() + other.len() {
                region = joined;
                absorbed.push(k);
                grew = true;
            }
        }
        if !grew {
            break;
        }
    }
    if absorbed.is_empty() {
        return (0, idx);
    }
    board.zones[idx].shapes = baked_shapes(&region);
    absorbed.sort_unstable();
    for &k in absorbed.iter().rev() {
        board.zones.remove(k);
    }
    (absorbed.len(), idx - absorbed.iter().filter(|&&k| k < idx).count())
}

/// The shapes that make `region`: a shape of straight lines that adds for each piece, one that takes away for each hole (a hole
/// smaller than [`MIN_HOLE_AREA`] is a gap a join left, and is filled).
fn baked_shapes(region: &[FillShape]) -> Vec<ZoneShape> {
    let mut out = vec![];
    for piece in region {
        let outer = clean_outline(&piece.outer);
        if outer.len() >= 3 {
            out.push(ZoneShape { shape: Shape::from_points(&outer), op: ShapeOp::Add });
        }
        for h in &piece.holes {
            let h = clean_outline(h);
            if h.len() >= 3 && signed_area(&h).abs() >= MIN_HOLE_AREA {
                out.push(ZoneShape { shape: Shape::from_points(&h), op: ShapeOp::Sub });
            }
        }
    }
    out
}

/// Bake the pour `board.zones[idx]`: its area (the shapes that add, minus those that take away) becomes shapes of straight lines, so the
/// vertices are the final ones. Returns false when the pour has no area.
pub fn bake_zone(board: &mut Board, idx: usize) -> bool {
    let Some(z) = board.zones.get(idx) else { return false };
    let region = z.region();
    if region.is_empty() {
        return false;
    }
    board.zones[idx].shapes = baked_shapes(&region);
    true
}

/// A hole of a joined pour smaller than this (mm²) is a gap the join left between the pours, not a keep-out someone drew: it is
/// filled (its copper is cut again round whatever of another net is in it).
const MIN_HOLE_AREA: f64 = 0.5;

/// The outline without points on top of each other (closer than 0.1 µm) and without points on a straight line (the corners
/// a union leaves where the old outlines crossed).
pub fn clean_outline(poly: &[Point]) -> Vec<Point> {
    let mut pts: Vec<Point> = vec![];
    for p in poly {
        if pts.last().is_none_or(|l| l.dist(*p) > 1e-4) {
            pts.push(*p);
        }
    }
    while pts.len() > 1 && pts[0].dist(pts[pts.len() - 1]) <= 1e-4 {
        pts.pop();
    }
    loop {
        let n = pts.len();
        if n < 4 {
            return pts;
        }
        let keep: Vec<Point> = (0..n)
            .filter(|&i| {
                let (a, p, c) = (pts[(i + n - 1) % n], pts[i], pts[(i + 1) % n]);
                ((p.x - a.x) * (c.y - p.y) - (p.y - a.y) * (c.x - p.x)).abs() > 1e-7
            })
            .map(|i| pts[i])
            .collect();
        if keep.len() == n || keep.len() < 3 {
            return pts;
        }
        pts = keep;
    }
}

/// Tidy the shapes of all pours: duplicate and straight-line points taken out of the shapes that have no arc, and shapes that take
/// away less than [`MIN_HOLE_AREA`] (mm²) dropped. Returns (points taken out, shapes dropped).
pub fn tidy_zones(board: &mut Board) -> (usize, usize) {
    let (mut points, mut dropped) = (0, 0);
    for z in &mut board.zones {
        for zs in &mut z.shapes {
            if zs.shape.verts.iter().any(|v| v.arc_mid.is_some()) {
                continue;
            }
            let pts: Vec<Point> = zs.shape.verts.iter().map(|v| v.p).collect();
            let clean = clean_outline(&pts);
            if clean.len() >= 3 && clean.len() < pts.len() {
                points += pts.len() - clean.len();
                zs.shape = Shape::from_points(&clean);
            }
        }
        let n = z.shapes.len();
        z.shapes.retain(|zs| zs.op != ShapeOp::Sub || signed_area(&zs.shape.flatten()).abs() >= MIN_HOLE_AREA);
        dropped += n - z.shapes.len();
    }
    (points, dropped)
}

/// Join every pour that overlaps or touches another of its net and layer. Returns how many pours were absorbed (the board has
/// that many pours fewer).
pub fn merge_all_zones(board: &mut Board) -> usize {
    let mut total = 0;
    let mut i = 0;
    while i < board.zones.len() {
        let (n, _) = merge_zone_outline(board, i);
        total += n;
        // pours before this one that were absorbed move it down: look at what is at this place now, until nothing joins
        if n == 0 {
            i += 1;
        }
    }
    total
}

/// Take away `shape` from every pour of layer `side` (of the net `net` when given, else of every net) that its box reaches: the
/// pour has no copper in it. The shape is added to the pour as a shape that takes away. Returns how many pours got it.
pub fn add_zone_cut(board: &mut Board, side: Side, net: Option<&str>, shape: &Shape) -> usize {
    let Some((lo, hi)) = shape.bounds() else { return 0 };
    let mut n = 0;
    for z in board.zones.iter_mut().filter(|z| z.side == side && net.is_none_or(|w| z.net == w)) {
        let Some((zl, zh)) = z.bounds() else { continue };
        if zl.x <= hi.x && zh.x >= lo.x && zl.y <= hi.y && zh.y >= lo.y {
            z.shapes.push(ZoneShape { shape: shape.clone(), op: ShapeOp::Sub });
            n += 1;
        }
    }
    n
}

/// Take away the shapes that take away from the pours of layer `side` (of the net `net` when given). Returns how many were removed.
pub fn clear_zone_holes(board: &mut Board, side: Side, net: Option<&str>) -> usize {
    let mut n = 0;
    for z in board.zones.iter_mut().filter(|z| z.side == side && net.is_none_or(|w| z.net == w)) {
        let before = z.shapes.len();
        z.shapes.retain(|zs| zs.op != ShapeOp::Sub);
        n += before - z.shapes.len();
    }
    n
}

/// The contours of pieces for the overlay engine: outer ones counter-clockwise, holes clockwise.
fn contours(shapes: &[FillShape]) -> Vec<Path> {
    let mut out = vec![];
    for s in shapes {
        out.push(ccw(&s.outer));
        for h in &s.holes {
            let mut p = ccw(h);
            p.reverse();
            out.push(p);
        }
    }
    out
}

/// The area (mm²) of the copper made of `shapes` (what lies in two of them is counted once), and with `within` = (centre, radius) only
/// the part of it inside that circle.
pub fn copper_area(shapes: &[FillShape], within: Option<(Point, f64)>) -> f64 {
    let joined = union(shapes);
    match within {
        None => fill_area(&joined),
        Some((c, r)) => {
            let clipped: Vec<FillShape> = contours(&joined)
                .overlay(&vec![circle(c, r)], OverlayRule::Intersect, FillRule::NonZero)
                .into_iter()
                .filter_map(|shape| {
                    let mut it = shape.into_iter();
                    let outer = to_points(&it.next()?);
                    Some(FillShape { outer, holes: it.map(|h| to_points(&h)).collect() })
                })
                .collect();
            fill_area(&clipped)
        }
    }
}

/// The copper that lies in both `a` and `b` (each joined into one shape first), as pieces.
pub fn overlap_shapes(a: &[FillShape], b: &[FillShape]) -> Vec<FillShape> {
    if a.is_empty() || b.is_empty() {
        return vec![];
    }
    contours(&union(a))
        .overlay(&contours(&union(b)), OverlayRule::Intersect, FillRule::NonZero)
        .into_iter()
        .filter_map(|shape| {
            let mut it = shape.into_iter();
            let outer = to_points(&it.next()?);
            (signed_area(&outer).abs() >= 1e-6).then(|| FillShape { outer, holes: it.map(|h| to_points(&h)).collect() })
        })
        .collect()
}

/// A pad, a track or a via as a piece of copper (for [`copper_area`]).
pub fn pad_piece(pos: Point, shape: PadShape) -> FillShape {
    FillShape { outer: to_points(&pad_path(pos, shape, 0.0)), holes: vec![] }
}

pub fn track_piece(a: Point, b: Point, width: f64) -> FillShape {
    FillShape { outer: to_points(&capsule(a, b, width / 2.0)), holes: vec![] }
}

pub fn via_piece(pos: Point, diameter: f64) -> FillShape {
    FillShape { outer: to_points(&circle(pos, diameter / 2.0)), holes: vec![] }
}

/// What of `a` is left once the shapes of `b` are taken out.
fn difference(a: &[FillShape], b: &[FillShape]) -> Vec<FillShape> {
    contours(a)
        .overlay(&contours(b), OverlayRule::Difference, FillRule::NonZero)
        .into_iter()
        .filter_map(|shape| {
            let mut it = shape.into_iter();
            let outer = to_points(&it.next()?);
            (signed_area(&outer).abs() >= 1e-6).then(|| FillShape { outer, holes: it.map(|h| to_points(&h)).collect() })
        })
        .collect()
}

/// The area of pieces (mm²), holes taken out.
pub fn fill_area(shapes: &[FillShape]) -> f64 {
    shapes.iter().map(|s| signed_area(&s.outer).abs() - s.holes.iter().map(|h| signed_area(h).abs()).sum::<f64>()).sum()
}

/// A pour whose area is partly taken by pours of other nets that come after it on the same layer (a later pour wins where they overlap).
#[derive(Clone, Debug)]
pub struct CoveredPour {
    /// Index in `board.zones`.
    pub zone: usize,
    /// The area of the pour as drawn (mm²) and how much of it a later pour takes.
    pub area: f64,
    pub lost: f64,
    /// The nets of the pours that take it.
    pub by: Vec<String>,
}

/// Every pour that a later pour of another net takes some of (before tracks and pads cut it): the outline of such a pour says more
/// copper than the board gets.
pub fn pours_covered_by_later(board: &Board) -> Vec<CoveredPour> {
    let mut out = vec![];
    for (i, z) in board.zones.iter().enumerate() {
        let later: Vec<&Zone> = board.zones[i + 1..].iter().filter(|o| o.side == z.side && o.net != z.net).collect();
        if later.is_empty() {
            continue;
        }
        let mine = z.region();
        let area = fill_area(&mine);
        if area <= 0.0 {
            continue;
        }
        let mut by: Vec<String> = vec![];
        let mut taken: Vec<FillShape> = vec![];
        for o in later {
            let o_region = o.region();
            if fill_area(&difference(&mine, &o_region)) < area - 1e-6 {
                let name = if o.net.is_empty() { "ネットなし".to_string() } else { o.net.clone() };
                if !by.contains(&name) {
                    by.push(name);
                }
                taken.extend(o_region);
            }
        }
        if by.is_empty() {
            continue;
        }
        let lost = area - fill_area(&difference(&mine, &union(&taken)));
        out.push(CoveredPour { zone: i, area, lost, by });
    }
    out
}

/// The pieces merged where they touch or overlap.
fn union(shapes: &[FillShape]) -> Vec<FillShape> {
    // outer contours counter-clockwise, holes clockwise, so the holes are subtracted
    let mut contours: Vec<Path> = vec![];
    for s in shapes {
        contours.push(ccw(&s.outer));
        for h in &s.holes {
            let mut p = ccw(h);
            p.reverse();
            contours.push(p);
        }
    }
    let none: Vec<Path> = vec![];
    contours
        .overlay(&none, OverlayRule::Union, FillRule::NonZero)
        .into_iter()
        .filter_map(|shape| {
            let mut it = shape.into_iter();
            let outer = to_points(&it.next()?);
            (signed_area(&outer).abs() >= 1e-6).then(|| FillShape { outer, holes: it.map(|h| to_points(&h)).collect() })
        })
        .collect()
}

/// The pours as they are drawn: pours of the same net on one layer that overlap or touch are one piece of copper, so they are
/// merged (drawn separately, the overlap would be painted twice). One entry per layer and net (pours without a net stay apart),
/// with the pieces and the net name (empty for a pour without a net); the entries come in the order of the first pour of each.
type MergedFills = Vec<(Side, String, Vec<FillShape>)>;
static MERGED_CACHE: std::sync::Mutex<Vec<((u64, u64), std::sync::Arc<MergedFills>)>> = std::sync::Mutex::new(Vec::new());

pub fn merged_fills(board: &Board, conn: &Connectivity) -> Vec<(Side, String, Vec<FillShape>)> {
    // kept for the last few states of the board, like the fills of the single pours
    let key = (geometry_key(board), nets_key(board, conn));
    if let Ok(cache) = MERGED_CACHE.lock()
        && let Some((_, v)) = cache.iter().find(|(k, _)| *k == key) {
            return (**v).clone();
        }
    let out = merged_fills_uncached(board, conn);
    if let Ok(mut cache) = MERGED_CACHE.lock() {
        if cache.len() >= 4 {
            cache.remove(0);
        }
        cache.push((key, std::sync::Arc::new(out.clone())));
    }
    out
}

fn merged_fills_uncached(board: &Board, conn: &Connectivity) -> Vec<(Side, String, Vec<FillShape>)> {
    let mut out: Vec<(Side, Option<String>, Vec<FillShape>)> = vec![];
    // every pour's raw copper once (the island test of each pour looks at the others of its net)
    // (the pours are independent of each other: one thread for each)
    let idx: Vec<usize> = (0..board.zones.len()).collect();
    let raws: Vec<Vec<FillShape>> = crate::par::par_map(&idx, |&i| raw_fill(board, &board.zones[i], conn));
    let fills: Vec<Vec<FillShape>> = crate::par::par_map(&idx, |&i| fill_from(board, &board.zones[i], conn, &raws));
    for (z, fill) in board.zones.iter().zip(fills) {
        let key = (!z.net.is_empty()).then(|| z.net.clone());
        match key.as_ref().and_then(|_| out.iter_mut().find(|(s, k, _)| *s == z.side && *k == key)) {
            Some((_, _, shapes)) => shapes.extend(fill),
            None => out.push((z.side, key, fill)),
        }
    }
    out.into_iter().map(|(s, k, shapes)| (s, k.clone().unwrap_or_default(), if k.is_some() { union(&shapes) } else { shapes })).collect()
}

type FillKey = (u64, u64, usize);

/// The fills worked out last, by (the copper's key, the nets of the copper, the pour's place in the list). The editor asks for the
/// same pours from several places for one state of the board (the picture, the pours in pieces, the thermal vias, the DRC): each
/// is a boolean operation over every track, pad and via, tens of milliseconds a pour, so a state is worked out once.
static FILL_CACHE: std::sync::Mutex<Vec<(FillKey, std::sync::Arc<Vec<FillShape>>)>> = std::sync::Mutex::new(Vec::new());
const FILL_CACHE_LEN: usize = 48;

fn nets_key(board: &Board, conn: &Connectivity) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (0..board.tracks.len()).for_each(|i| conn.track_net(i).hash(&mut h));
    (0..board.pads.len()).for_each(|j| conn.pad_net(j).hash(&mut h));
    (0..board.vias.len()).for_each(|k| conn.via_net(k).hash(&mut h));
    h.finish()
}

fn raw_fill(board: &Board, zone: &Zone, conn: &Connectivity) -> Vec<FillShape> {
    let Some(me) = board.zones.iter().position(|z| std::ptr::eq(z, zone)) else { return raw_fill_uncached(board, zone, conn) };
    let key: FillKey = (geometry_key(board), nets_key(board, conn), me);
    if let Ok(cache) = FILL_CACHE.lock()
        && let Some((_, v)) = cache.iter().find(|(k, _)| *k == key) {
            return (**v).clone();
        }
    let fill = raw_fill_uncached(board, zone, conn);
    if let Ok(mut cache) = FILL_CACHE.lock() {
        if cache.len() >= FILL_CACHE_LEN {
            cache.remove(0);
        }
        cache.push((key, std::sync::Arc::new(fill.clone())));
    }
    fill
}

/// What the pour gives up round the pads of small chips of its own net (`Zone::thermal_small`): a ring as wide as the pour's thermal gap,
/// but for four spokes, so that the pad warms up as fast as the chip's other one. A pad that would keep fewer than two of its spokes
/// (the rest end in the clearance of something else, `cuts`) stays solid.
fn small_pad_reliefs(board: &Board, zone: &Zone, region: &[FillShape], cuts: &[Path], mine: impl Fn(usize) -> bool) -> Vec<Path> {
    let mut out = vec![];
    for j in crate::drc::small_chips(board).into_iter().flat_map(|c| [c.1, c.2]).filter(|&j| board.pads[j].side == zone.side && mine(j)) {
        let p = &board.pads[j];
        let (w, h) = p.shape.size();
        // (on a tiny pad four full spokes would be most of its edge)
        let spoke = zone.spoke_width.min(0.2 * (w + h)).max(board.rules.min_track_width + 0.01);
        let reach = zone.thermal_gap + 0.05;
        let open = [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)]
            .iter()
            .filter(|(dx, dy)| {
                let end = Point::new(p.pos.x + dx * (w / 2.0 + reach + 0.1), p.pos.y + dy * (h / 2.0 + reach + 0.1));
                region.iter().any(|s| inside_shape(s, end)) && !cuts.iter().any(|c| crate::geom::inside_polygon(&to_points(c), end))
            })
            .count();
        if open < 2 {
            continue;
        }
        let ring: Vec<Path> = vec![pad_path(p.pos, p.shape, zone.thermal_gap)];
        let keep: Vec<Path> = vec![pad_path(p.pos, p.shape, 0.0), rounded_rect(p.pos, w / 2.0 + reach, spoke / 2.0, 0.0), rounded_rect(p.pos, spoke / 2.0, h / 2.0 + reach, 0.0)];
        out.extend(ring.overlay(&keep, OverlayRule::Difference, FillRule::NonZero).into_iter().filter_map(|s| s.into_iter().next()));
    }
    out
}

fn raw_fill_uncached(board: &Board, zone: &Zone, conn: &Connectivity) -> Vec<FillShape> {
    let region = zone.region();
    if region.is_empty() {
        return vec![];
    }
    let c = zone.clearance;
    let side = zone.side;
    let same = |net: Option<&str>| !zone.net.is_empty() && net == Some(zone.net.as_str());
    // what the pour keeps from copper of a net: its own clearance, or more where the net classes ask for more
    let classed = !board.net_classes.is_empty();
    let gap = |net: Option<&str>| {
        let need = if classed { board.clearance_between(Some(zone.net.as_str()), net) } else { 0.0 };
        if need > board.rules.min_clearance + 1e-9 { c.max(need) } else { c }
    };
    let mut cuts: Vec<Path> = vec![];
    for (i, t) in board.tracks.iter().enumerate().filter(|(_, t)| t.side == side) {
        if !same(conn.track_net(i)) {
            cuts.push(capsule(t.a, t.b, t.width / 2.0 + gap(conn.track_net(i))));
        }
    }
    for (j, p) in board.pads.iter().enumerate().filter(|(_, p)| p.drill.is_some() || p.side == side) {
        if !same(conn.pad_net(j)) {
            cuts.push(pad_path(p.pos, p.shape, gap(conn.pad_net(j))));
            if p.mask_open > 0.0 {
                cuts.push(circle(p.pos, p.keep_clear()));
            }
        }
    }
    cuts.extend(row_bridges(board, side, |j| (!same(conn.pad_net(j))).then(|| gap(conn.pad_net(j)))));
    // the finish's copper (teardrops, fillets) of other nets, grown by the clearance: the polygon and a disc swept along its edges,
    // so the pour follows its curves at the same distance
    for pc in board.pour_cuts.iter().filter(|pc| pc.side == side && pc.outline.len() >= 3 && !same(pc.net.as_deref())) {
        cuts.push(ccw(&pc.outline));
        let (m, c) = (pc.outline.len(), gap(pc.net.as_deref()));
        for i in 0..m {
            cuts.push(capsule(pc.outline[i], pc.outline[(i + 1) % m], c));
        }
    }
    for k in board.keepouts.iter().filter(|k| k.pours && k.on(side) && k.polygon.len() >= 3) {
        cuts.push(k.polygon.iter().map(|p| [p.x, p.y]).collect());
    }
    for (k, v) in board.vias.iter().enumerate() {
        if !same(conn.via_net(k)) {
            cuts.push(circle(v.pos, v.diameter / 2.0 + gap(conn.via_net(k))));
        }
    }
    for h in &board.holes {
        // a slot is cleared with circles along its centre line
        let (a, b) = h.ends();
        let steps = ((a.dist(b) / (h.drill / 2.0).max(0.05)).ceil() as usize).max(1);
        for k in 0..=steps {
            let t = k as f64 / steps as f64;
            cuts.push(circle(Point::new(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t), h.drill / 2.0 + c));
        }
    }
    // a later pour of another net on the same layer wins where they overlap; this one keeps its clearance from it
    if let Some(me) = board.zones.iter().position(|z| std::ptr::eq(z, zone)) {
        for other in board.zones[me + 1..].iter().filter(|o| o.side == side && !same(Some(o.net.as_str()))) {
            let c = gap(Some(other.net.as_str()));
            for piece in other.region() {
                cuts.push(ccw(&piece.outer));
                let m = piece.outer.len();
                for i in 0..m {
                    cuts.push(capsule(piece.outer[i], piece.outer[(i + 1) % m], c));
                }
            }
        }
    }
    if zone.thermal_small {
        let rings = small_pad_reliefs(board, zone, &region, &cuts, |j| same(conn.pad_net(j)));
        cuts.extend(rings);
    }
    let n = board.outline.len();
    let edge = c.max(board.rules.edge_clearance);
    if n >= 3 {
        for i in 0..n {
            cuts.push(capsule(board.outline[i], board.outline[(i + 1) % n], edge));
        }
    }
    // only what reaches the pour can cut it (a small pour among many tracks and pads is cut by a handful of them)
    let (mut lo, mut hi) = ([f64::MAX; 2], [f64::MIN; 2]);
    for piece in &region {
        for p in &piece.outer {
            lo = [lo[0].min(p.x), lo[1].min(p.y)];
            hi = [hi[0].max(p.x), hi[1].max(p.y)];
        }
    }
    cuts.retain(|path| {
        let (mut plo, mut phi) = ([f64::MAX; 2], [f64::MIN; 2]);
        for q in path {
            plo = [plo[0].min(q[0]), plo[1].min(q[1])];
            phi = [phi[0].max(q[0]), phi[1].max(q[1])];
        }
        plo[0] <= hi[0] && phi[0] >= lo[0] && plo[1] <= hi[1] && phi[1] >= lo[1]
    });
    // the area of the pour: the outer contour of each piece counter-clockwise, its holes clockwise
    let mut subject: Vec<Path> = vec![];
    for piece in &region {
        subject.push(ccw(&piece.outer));
        for h in &piece.holes {
            let mut hp = ccw(h);
            hp.reverse();
            subject.push(hp);
        }
    }
    let inside = if n >= 3 { subject.overlay(&ccw(&board.outline), OverlayRule::Intersect, FillRule::NonZero) } else { vec![subject] };
    let mut out = vec![];
    let rho = board.rules.min_track_width / 2.0;
    for shape in inside {
        let cut = if cuts.is_empty() { vec![shape] } else { shape.overlay(&cuts, OverlayRule::Difference, FillRule::NonZero) };
        for s in opened(cut, rho) {
            let mut it = s.into_iter();
            let Some(outer) = it.next() else { continue };
            let outer = to_points(&outer);
            if signed_area(&outer).abs() < 1e-6 {
                continue;
            }
            out.push(FillShape { outer, holes: it.map(|h| to_points(&h)).collect() });
        }
    }
    out
}

/// The clearances of neighbouring pads in a row (one part's pads of one size side by side, both cut out of the pour, with
/// nothing of the part between them) whose clearances overlap, bridged into one rounded rectangle: the pour's edge along a
/// fine-pitch row is then straight, where it would go in and out between the rounded corners of each pad's clearance. What
/// it takes is only the tips between two clearances, too thin for copper. A pad of the pour's net in the row is not cut, so
/// its two neighbours are not bridged and the pour still reaches it. `cut`: the clearance of the pads that are cut out (pads with
/// different ones are not bridged).
fn row_bridges(board: &Board, side: Side, cut: impl Fn(usize) -> Option<f64>) -> Vec<Path> {
    let mut by_part: std::collections::HashMap<&str, Vec<usize>> = std::collections::HashMap::new();
    for (j, p) in board.pads.iter().enumerate() {
        if !p.refdes.is_empty() && (p.drill.is_some() || p.side == side) {
            by_part.entry(p.refdes.as_str()).or_default().push(j);
        }
    }
    let mut out = vec![];
    for pads in by_part.values() {
        for (k, &i) in pads.iter().enumerate() {
            for &j in &pads[k + 1..] {
                let (a, b) = (&board.pads[i], &board.pads[j]);
                if a.shape != b.shape || matches!(a.shape, PadShape::Poly(_)) {
                    continue;
                }
                let (Some(c), Some(other)) = (cut(i), cut(j)) else { continue };
                if c != other {
                    continue;
                }
                let (w, h) = a.shape.size();
                let (dx, dy) = ((b.pos.x - a.pos.x).abs(), (b.pos.y - a.pos.y).abs());
                // side by side along x or y, their clearances overlapping
                let along_x = dy < 1e-6 && dx - w < 2.0 * c;
                let along_y = dx < 1e-6 && dy - h < 2.0 * c;
                if !(along_x || along_y) {
                    continue;
                }
                // nothing of the part between them (a pad of the pour's net there keeps the way to it)
                let (lo, hi) = (Point::new(a.pos.x.min(b.pos.x), a.pos.y.min(b.pos.y)), Point::new(a.pos.x.max(b.pos.x), a.pos.y.max(b.pos.y)));
                let between = pads.iter().any(|&m| m != i && m != j && {
                    let q = board.pads[m].pos;
                    q.x >= lo.x - 1e-6 && q.x <= hi.x + 1e-6 && q.y >= lo.y - 1e-6 && q.y <= hi.y + 1e-6
                });
                if between {
                    continue;
                }
                let r = (a.shape.corner_radius().min(w.min(h) / 2.0) + c).min(CLEARANCE_CORNER.max(a.shape.corner_radius()));
                let mid = Point::new((a.pos.x + b.pos.x) / 2.0, (a.pos.y + b.pos.y) / 2.0);
                out.push(rounded_rect(mid, (dx + w) / 2.0 + c - r, (dy + h) / 2.0 + c - r, r));
            }
        }
    }
    out
}

/// The pour without what is narrower than `2 rho` (KiCad's "minimum width" of a zone): shrunk by `rho`, then grown back by
/// it. The tips that poke into the notches between the clearances of a row of fine-pitch pads, and slivers the fab could not
/// make, go; what is left follows the clearances with corners of radius `rho`. Taken together with the pour before (the
/// offsets are rounded to a grid), so it never reaches into the clearance.
fn opened(shapes: Vec<Vec<Path>>, rho: f64) -> Vec<Vec<Path>> {
    if rho <= 1e-6 || shapes.is_empty() {
        return shapes;
    }
    let join = LineJoin::Round(0.1);
    let thin = shapes.outline(&OutlineStyle::new(-rho).line_join(join.clone()));
    if thin.is_empty() {
        return vec![];
    }
    let grown: Vec<Path> = thin.outline(&OutlineStyle::new(rho).line_join(join)).into_iter().flatten().collect();
    let before: Vec<Path> = shapes.into_iter().flatten().collect();
    grown.overlay(&before, OverlayRule::Intersect, FillRule::NonZero)
}

/// True when a pad, via or track end of the zone's net lies inside the pour piece `shape`.
fn touches_net(board: &Board, zone: &Zone, conn: &Connectivity, shape: &FillShape) -> bool {
    use crate::geom::inside_polygon;
    let net = Some(zone.net.as_str());
    let inside = |p: Point| inside_polygon(&shape.outer, p) && !shape.holes.iter().any(|h| inside_polygon(h, p));
    board.pads.iter().enumerate().any(|(j, p)| conn.pad_net(j) == net && (p.drill.is_some() || p.side == zone.side) && inside(p.pos))
        || board.vias.iter().enumerate().any(|(k, v)| conn.via_net(k) == net && inside(v.pos))
        || board.tracks.iter().enumerate().any(|(i, t)| t.side == zone.side && conn.track_net(i) == net && (inside(t.a) || inside(t.b)))
}

/// A quick hasher for the keys that tell whether something changed (not for anything kept or sent anywhere, and not against an attacker): one
/// multiplication a word, about four times as fast as the standard one, which matters for the keys worked out every frame.
#[derive(Default, Clone, Copy)]
pub struct FastHasher(u64);

impl std::hash::Hasher for FastHasher {
    fn write(&mut self, bytes: &[u8]) {
        for c in bytes.chunks(8) {
            let mut b = [0u8; 8];
            b[..c.len()].copy_from_slice(c);
            // the length too, so that "a" and "a " differ
            self.write_u64(u64::from_le_bytes(b) ^ ((c.len() as u64) << 56));
        }
    }

    fn write_u64(&mut self, v: u64) {
        self.0 = (self.0.rotate_left(5) ^ v).wrapping_mul(0x517c_c1b7_2722_0a95);
    }

    fn write_u8(&mut self, v: u8) {
        self.write_u64(v as u64);
    }

    fn write_u32(&mut self, v: u32) {
        self.write_u64(v as u64);
    }

    fn write_usize(&mut self, v: usize) {
        self.write_u64(v as u64);
    }

    fn write_i64(&mut self, v: i64) {
        self.write_u64(v as u64);
    }

    fn finish(&self) -> u64 {
        // one more mixing, so that the last word moves every bit
        let mut x = self.0;
        x ^= x >> 33;
        x = x.wrapping_mul(0xff51_afd7_ed55_8ccd);
        x ^= x >> 33;
        x
    }
}

/// A number that changes whenever something a pour depends on changes (zones, copper, holes, outline,
/// nets), so a drawn pour can be kept until then.
pub fn geometry_key(board: &Board) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = FastHasher::default();
    let f = |h: &mut FastHasher, v: f64| v.to_bits().hash(h);
    let pt = |h: &mut FastHasher, p: Point| {
        p.x.to_bits().hash(h);
        p.y.to_bits().hash(h);
    };
    for z in &board.zones {
        z.net.hash(&mut h);
        z.side.hash(&mut h);
        z.thermal.hash(&mut h);
        if z.thermal_small {
            // (which pads belong to a small chip, too)
            true.hash(&mut h);
            f(&mut h, z.thermal_gap);
            f(&mut h, z.spoke_width);
            board.pads.iter().for_each(|p| p.refdes.hash(&mut h));
        }
        z.remove_islands.hash(&mut h);
        f(&mut h, z.clearance);
        for zs in &z.shapes {
            (zs.op as u8).hash(&mut h);
            zs.shape.verts.len().hash(&mut h);
            for v in &zs.shape.verts {
                pt(&mut h, v.p);
                if let Some(m) = v.arc_mid {
                    pt(&mut h, m);
                }
            }
        }
    }
    for t in &board.tracks {
        t.side.hash(&mut h);
        pt(&mut h, t.a);
        pt(&mut h, t.b);
        f(&mut h, t.width);
    }
    // keep-out areas cut the pours and are part of what the DRC sees
    for k in &board.keepouts {
        (k.tracks, k.vias, k.pours, k.parts).hash(&mut h);
        k.layers.hash(&mut h);
        for p in &k.polygon {
            pt(&mut h, *p);
        }
    }
    for p in &board.pads {
        pt(&mut h, p.pos);
        let (w, hh) = p.shape.size();
        f(&mut h, w);
        f(&mut h, hh);
        f(&mut h, p.shape.corner_radius());
        if let PadShape::Poly(poly) = p.shape {
            poly.points().iter().for_each(|q| pt(&mut h, *q));
        }
        p.drill.map(f64::to_bits).hash(&mut h);
        p.side.hash(&mut h);
        p.net.hash(&mut h);
    }
    for v in &board.vias {
        pt(&mut h, v.pos);
        f(&mut h, v.diameter);
    }
    for hole in &board.holes {
        pt(&mut h, hole.pos);
        f(&mut h, hole.drill);
        f(&mut h, hole.slot);
        f(&mut h, hole.slot_v as u8 as f64);
    }
    for p in &board.outline {
        pt(&mut h, *p);
    }
    f(&mut h, board.rules.edge_clearance);
    f(&mut h, board.rules.min_track_width);
    if !board.net_classes.is_empty() {
        f(&mut h, board.rules.min_clearance);
        for c in &board.net_classes {
            (&c.name, &c.nets).hash(&mut h);
            f(&mut h, c.clearance);
        }
        for g in &board.class_gaps {
            (&g.a, &g.b).hash(&mut h);
            f(&mut h, g.clearance);
        }
    }
    h.finish() ^ cuts_key(&board.pour_cuts)
}

/// The part of [`geometry_key`] for the finish's copper that the pours go round ([`Board::pour_cuts`]; 0 for none).
pub fn cuts_key(cuts: &[crate::model::PourCut]) -> u64 {
    use std::hash::{Hash, Hasher};
    if cuts.is_empty() {
        return 0;
    }
    let mut h = FastHasher::default();
    for pc in cuts {
        pc.side.hash(&mut h);
        pc.net.hash(&mut h);
        for p in &pc.outline {
            p.x.to_bits().hash(&mut h);
            p.y.to_bits().hash(&mut h);
        }
    }
    h.finish()
}

#[cfg(test)]
mod fast_key_tests {
    use super::*;
    use std::hash::{Hash, Hasher};

    #[test]
    fn the_fast_hasher_tells_values_and_lengths_apart() {
        let h = |f: &dyn Fn(&mut FastHasher)| {
            let mut x = FastHasher::default();
            f(&mut x);
            x.finish()
        };
        assert_eq!(h(&|x| 1.5f64.to_bits().hash(x)), h(&|x| 1.5f64.to_bits().hash(x)));
        assert_ne!(h(&|x| 1.5f64.to_bits().hash(x)), h(&|x| 1.5000000000000002f64.to_bits().hash(x)));
        assert_ne!(h(&|x| "a".hash(x)), h(&|x| "a ".hash(x)));
        assert_ne!(h(&|x| ("ab", "c").hash(x)), h(&|x| ("a", "bc").hash(x)));
    }

    #[test]
    fn the_geometry_key_follows_the_copper() {
        let mut b = Board::new("t", 30.0, 20.0);
        b.pads.push(Pad::new(Point::new(5.0, 5.0), PadShape::Circle { d: 1.0 }, None, Side::Top));
        let k0 = geometry_key(&b);
        assert_eq!(k0, geometry_key(&b));
        b.pads[0].pos.x += 0.001;
        assert_ne!(k0, geometry_key(&b), "a pad moved by a micrometre");
        let k1 = geometry_key(&b);
        b.tracks.push(Track { side: Side::Top, a: Point::new(0.0, 0.0), b: Point::new(1.0, 0.0), width: 0.2 });
        assert_ne!(k1, geometry_key(&b));
    }
}

#[cfg(test)]
mod merge_outline_tests {
    use super::*;

    fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<Point> {
        vec![Point::new(x0, y0), Point::new(x1, y0), Point::new(x1, y1), Point::new(x0, y1)]
    }

    #[test]
    fn overlapping_pours_of_one_net_become_one_outline() {
        let mut b = Board::new("t", 50.0, 50.0);
        b.zones.push(Zone::new("GND", Side::Top, rect(0.0, 0.0, 10.0, 10.0)));
        b.zones.push(Zone::new("5V", Side::Top, rect(5.0, 5.0, 15.0, 15.0)));
        b.zones.push(Zone::new("GND", Side::Top, rect(20.0, 0.0, 30.0, 10.0)));
        b.zones.push(Zone::new("GND", Side::Top, rect(8.0, 2.0, 12.0, 6.0)));
        let (n, at) = merge_zone_outline(&mut b, 3);
        assert_eq!(n, 1);
        assert_eq!(b.zones.len(), 3);
        assert_eq!(b.zones[at].net, "GND");
        assert!(signed_area(&b.zones[at].outline()).abs() > 100.0);
    }

    #[test]
    fn a_ring_becomes_one_pour_with_a_hole() {
        let mut b = Board::new("t", 50.0, 50.0);
        b.zones.push(Zone::new("GND", Side::Top, vec![Point::new(0.0, 0.0), Point::new(10.0, 0.0), Point::new(10.0, 3.0), Point::new(0.0, 3.0)]));
        b.zones.push(Zone::new("GND", Side::Top, vec![Point::new(0.0, 3.0), Point::new(3.0, 3.0), Point::new(3.0, 10.0), Point::new(0.0, 10.0)]));
        b.zones.push(Zone::new("GND", Side::Top, vec![Point::new(0.0, 10.0), Point::new(10.0, 10.0), Point::new(10.0, 7.0), Point::new(0.0, 7.0)]));
        b.zones.push(Zone::new("GND", Side::Top, vec![Point::new(7.0, 3.0), Point::new(10.0, 3.0), Point::new(10.0, 7.0), Point::new(7.0, 7.0)]));
        let (n, at) = merge_zone_outline(&mut b, 3);
        assert_eq!(n, 3, "the four pours are one ring");
        assert_eq!(b.zones.len(), 1);
        assert_eq!(b.zones[at].holes().len(), 1, "the ring has its hole");
    }

    #[test]
    fn a_hole_leaves_no_copper_and_is_kept_when_pours_join() {
        let mut b = Board::new("t", 50.0, 50.0);
        b.zones.push(Zone::new("GND", Side::Top, rect(0.0, 0.0, 20.0, 20.0)));
        assert_eq!(add_zone_cut(&mut b, Side::Top, None, &Shape::from_points(&rect(5.0, 5.0, 8.0, 8.0))), 1);
        assert!(!b.zones[0].contains(Point::new(6.0, 6.0)) && b.zones[0].contains(Point::new(2.0, 2.0)));
        let conn = crate::drc::connectivity(&b);
        let fill = zone_fill(&b, &b.zones[0], &conn);
        assert!(fill.iter().all(|s| !s.holes.is_empty() || signed_area(&s.outer).abs() < 399.0), "the pour is cut by the hole");
        // a second pour that overlaps it joins, and the hole stays
        b.zones.push(Zone::new("GND", Side::Top, rect(15.0, 0.0, 30.0, 20.0)));
        assert_eq!(merge_all_zones(&mut b), 1);
        assert_eq!(b.zones.len(), 1);
        assert_eq!(b.zones[0].holes().len(), 1);
        assert_eq!(clear_zone_holes(&mut b, Side::Top, None), 1);
    }

    #[test]
    fn tidy_takes_out_duplicate_and_straight_points_and_small_gaps() {
        let mut b = Board::new("t", 50.0, 50.0);
        let mut z = Zone::new("GND", Side::Top, vec![Point::new(0.0, 0.0), Point::new(5.0, 0.0), Point::new(5.0, 0.0), Point::new(10.0, 0.0), Point::new(10.0, 10.0), Point::new(0.0, 10.0)]);
        z.add_hole(&rect(2.0, 2.0, 2.4, 2.4)); // 0.16 mm²: a gap
        z.add_hole(&rect(5.0, 5.0, 8.0, 8.0)); // a keep-out
        b.zones.push(z);
        let (points, holes) = tidy_zones(&mut b);
        assert_eq!((b.zones[0].outline().len(), b.zones[0].holes().len(), holes), (4, 1, 1));
        assert!(points >= 2);
    }

    #[test]
    fn merge_all_joins_pours_that_were_never_merged() {
        let mut b = Board::new("t", 50.0, 50.0);
        b.zones.push(Zone::new("A", Side::Top, rect(0.0, 0.0, 10.0, 10.0)));
        b.zones.push(Zone::new("A", Side::Top, rect(5.0, 0.0, 15.0, 10.0)));
        b.zones.push(Zone::new("A", Side::Top, rect(40.0, 0.0, 45.0, 5.0)));
        b.zones.push(Zone::new("A", Side::Top, rect(12.0, 0.0, 20.0, 10.0)));
        assert_eq!(merge_all_zones(&mut b), 2);
        assert_eq!(b.zones.len(), 2);
    }
}
