//! A pad of any outline: a polygon with straight and arc sides, as the makers draw the land of a power package's tab or a
//! shunt's four-terminal pad.
//!
//! [`crate::model::PadShape`] is copied around everywhere (every check, the router and the writers take it by value), so the
//! outline itself lives once in a table for the life of the program and a [`PolyPad`] is only a reference to it. Two pads of
//! the same outline (to 1 nm) refer to the same entry, which makes comparing them cheap too. A board has a handful of such
//! outlines, in at most eight orientations.
//!
//! The outline is relative to the pad's position. The position is where a track ends and where the ratsnest points, so it
//! must be in the copper: [`PolyPad::new`] refuses an outline that leaves it out, and [`anchor`] finds a good one.

use crate::drc::geo::{point_seg, segs_intersect};
use crate::geom::{inside_polygon, signed_area};
use crate::model::Point;
use crate::shape::{Shape, Vertex};
use i_overlay::mesh::float::outline::offset::OutlineOffset;
use i_overlay::mesh::float::style::{LineJoin, OutlineStyle};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

/// The smallest copper area (mm²) that is still a pad.
const MIN_AREA: f64 = 1e-4;
/// The most corners (after the arcs are cut into short lines) a pad may have: a Gerber outline macro takes 5000.
const MAX_POINTS: usize = 2000;

#[derive(Debug)]
struct Outline {
    shape: Shape,
    /// The outline as short straight lines, counter-clockwise.
    points: Vec<Point>,
    lo: Point,
    hi: Point,
    area: f64,
    /// The outline cut into triangles, for drawing (made the first time it is asked for).
    triangles: OnceLock<Vec<[Point; 3]>>,
}

/// An outline of the table (see the module).
#[derive(Clone, Copy)]
pub struct PolyPad(&'static Outline);

impl PartialEq for PolyPad {
    fn eq(&self, o: &PolyPad) -> bool {
        std::ptr::eq(self.0, o.0)
    }
}

impl Eq for PolyPad {}

impl std::fmt::Debug for PolyPad {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "PolyPad({:?})", self.0.shape.verts)
    }
}

type Key = Vec<(i64, i64, Option<(i64, i64)>)>;

fn table() -> &'static Mutex<HashMap<Key, &'static Outline>> {
    static T: OnceLock<Mutex<HashMap<Key, &'static Outline>>> = OnceLock::new();
    T.get_or_init(Default::default)
}

fn nm(v: f64) -> i64 {
    (v * 1e6).round() as i64
}

/// Does the outline cross or touch itself (two sides that are not neighbours, or a side folded back on its neighbour)?
fn crosses_itself(p: &[Point]) -> bool {
    let n = p.len();
    (0..n).any(|i| {
        let (a, b) = (p[i], p[(i + 1) % n]);
        let c = p[(i + 2) % n];
        // folded back: the next side runs along this one, the other way
        let (ux, uy, vx, vy) = (b.x - a.x, b.y - a.y, c.x - b.x, c.y - b.y);
        if (ux * vy - uy * vx).abs() < 1e-12 && ux * vx + uy * vy < 0.0 {
            return true;
        }
        (i + 2..n).any(|j| (j + 1) % n != i && segs_intersect(a, b, p[j], p[(j + 1) % n]))
    })
}

impl PolyPad {
    /// The pad with the outline `shape`, relative to the pad's position. Refused, with the reason, when it is not one plain
    /// outline round the position.
    pub fn new(shape: &Shape) -> Result<PolyPad, String> {
        let pts = clean(shape);
        if pts.iter().any(|p| !p.x.is_finite() || !p.y.is_finite()) {
            return Err("多角形のパッドの角の座標が数値ではありません".into());
        }
        if pts.len() > MAX_POINTS {
            return Err(format!("多角形のパッドの角が多すぎます ({} 個。円弧も短い線に分けて数えます)。{MAX_POINTS} 個までにしてください", pts.len()));
        }
        if pts.len() > 2 && crosses_itself(&pts) {
            return Err("多角形のパッドの辺どうしが交わっています。角を動かして、交わらない 1 つの形にしてください".into());
        }
        if pts.len() < 3 || signed_area(&pts).abs() < MIN_AREA {
            return Err("多角形のパッドには、面積のある 3 つ以上の角が要ります".into());
        }
        if !inside_polygon(&pts, Point::default()) {
            return Err("多角形のパッドの位置 (x, y) が、銅の外にあります。配線はパッドの位置につながるので、銅の内側に置いてください".into());
        }
        Ok(PolyPad::intern(shape.clone()))
    }

    fn intern(shape: Shape) -> PolyPad {
        let key: Key = shape.verts.iter().map(|v| (nm(v.p.x), nm(v.p.y), v.arc_mid.map(|m| (nm(m.x), nm(m.y))))).collect();
        let mut t = table().lock().unwrap_or_else(|e| e.into_inner());
        PolyPad(t.entry(key).or_insert_with(|| {
            let mut points = clean(&shape);
            let area = signed_area(&points);
            if area < 0.0 {
                points.reverse();
            }
            let (lo, hi) = bounds(&points);
            Box::leak(Box::new(Outline { shape, points, lo, hi, area: area.abs(), triangles: OnceLock::new() }))
        }))
    }

    /// The outline as it was drawn (corners and arcs), relative to the pad's position.
    pub fn shape(&self) -> &'static Shape {
        &self.0.shape
    }

    /// The outline as short straight lines, counter-clockwise, relative to the pad's position.
    pub fn points(&self) -> &'static [Point] {
        &self.0.points
    }

    /// The same round `pos`.
    pub fn at(&self, pos: Point) -> Vec<Point> {
        self.0.points.iter().map(|p| Point::new(pos.x + p.x, pos.y + p.y)).collect()
    }

    /// The outline as triangles, for drawing.
    pub fn triangles(&self) -> &'static [[Point; 3]] {
        self.0.triangles.get_or_init(|| crate::geom::triangulate(&self.0.points))
    }

    /// The box round the outline: its low and high corner, relative to the pad's position.
    pub fn bounds(&self) -> (Point, Point) {
        (self.0.lo, self.0.hi)
    }

    pub fn area(&self) -> f64 {
        self.0.area
    }

    /// The distance from `p` (relative to the pad's position) to the outline, negative inside.
    pub fn distance(&self, p: Point) -> f64 {
        signed_distance(&self.0.points, p)
    }

    /// How far from the pad's position the outline is in the direction `(c, s)` (a unit vector): the last time it is crossed.
    pub fn exit(&self, c: f64, s: f64) -> f64 {
        let k = &self.0.points;
        (0..k.len())
            .filter_map(|i| {
                let (a, b) = (k[i], k[(i + 1) % k.len()]);
                // the side's ends to the left and right of the ray, and how far along it they are
                let (na, nb) = (c * a.y - s * a.x, c * b.y - s * b.x);
                if (na > 0.0) == (nb > 0.0) {
                    return None;
                }
                let t = na / (na - nb);
                Some((c * a.x + s * a.y) * (1.0 - t) + (c * b.x + s * b.y) * t)
            })
            .fold(0.0, f64::max)
    }

    /// How far from `p` (in the copper) the outline is in the direction `(c, s)`: the first time it is met.
    pub fn reach(&self, p: Point, c: f64, s: f64) -> f64 {
        let k = &self.0.points;
        (0..k.len())
            .filter_map(|i| {
                let (a, b) = (k[i], k[(i + 1) % k.len()]);
                let (a, b) = ((a.x - p.x, a.y - p.y), (b.x - p.x, b.y - p.y));
                let (na, nb) = (c * a.1 - s * a.0, c * b.1 - s * b.0);
                if (na > 0.0) == (nb > 0.0) {
                    return None;
                }
                let t = na / (na - nb);
                Some((c * a.0 + s * a.1) * (1.0 - t) + (c * b.0 + s * b.1) * t).filter(|d| *d >= -1e-9)
            })
            .fold(f64::MAX, f64::min)
            .max(0.0)
    }

    /// The point of the copper nearest to `p` that is `inset` mm in from the edge (less where the pad is not that wide): where a track
    /// that comes to `p` ends, with its width on the pad and not along its edge.
    pub fn nearest(&self, p: Point, inset: f64) -> Point {
        if inside_polygon(&self.0.points, p) {
            return p;
        }
        let on = |o: PolyPad| Shape::from_points(&o.0.points).nearest_edge(p).map(|(_, q, d)| (q, d));
        let Some((edge, d)) = on(*self) else { return Point::default() };
        // (a piece narrower than the inset is gone from the shrunk outline, and the nearest point of the rest may be far off)
        [inset, inset / 2.0, inset / 4.0].into_iter().filter_map(|t| on(self.grown(-t)?).filter(|(_, far)| *far <= d + 2.0 * t)).map(|(q, _)| q).next().unwrap_or(edge)
    }

    /// Turned a quarter turn counter-clockwise.
    pub fn rotated90(&self) -> PolyPad {
        PolyPad::intern(self.0.shape.rotated90(Point::default()))
    }

    /// Seen from the other face of the board: left and right swapped.
    pub fn mirrored(&self) -> PolyPad {
        let m = |p: Point| Point::new(-p.x, p.y);
        PolyPad::intern(Shape { verts: self.0.shape.verts.iter().map(|v| Vertex { p: m(v.p), arc_mid: v.arc_mid.map(m) }).collect() })
    }

    /// The outline moved `d` outwards on every side (inwards when negative), its corners rounded. `None` when nothing is left.
    /// A notch narrower than twice `d` closes; where shrinking parts the pad, the biggest piece stays.
    pub fn grown(&self, d: f64) -> Option<PolyPad> {
        if d.abs() < 1e-9 {
            return Some(*self);
        }
        let path: Vec<[f64; 2]> = self.0.points.iter().map(|p| [p.x, p.y]).collect();
        let grown = vec![path].outline(&OutlineStyle::new(d).line_join(LineJoin::Round(0.15)));
        let best = grown.into_iter().filter_map(|s| s.into_iter().next()).map(|c| c.iter().map(|p| Point::new(p[0], p[1])).collect::<Vec<_>>()).max_by(|a, b| signed_area(a).abs().total_cmp(&signed_area(b).abs()))?;
        (best.len() >= 3 && signed_area(&best).abs() > 1e-9).then(|| PolyPad::intern(Shape::from_points(&best)))
    }
}

impl Serialize for PolyPad {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        self.0.shape.serialize(s)
    }
}

impl<'de> Deserialize<'de> for PolyPad {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<PolyPad, D::Error> {
        PolyPad::new(&Shape::deserialize(d)?).map_err(serde::de::Error::custom)
    }
}

/// The outline as points, without one that repeats the point before it.
fn clean(shape: &Shape) -> Vec<Point> {
    let mut pts = shape.flatten();
    pts.dedup_by(|a, b| a.dist(*b) < 1e-7);
    while pts.len() > 1 && pts[0].dist(pts[pts.len() - 1]) < 1e-7 {
        pts.pop();
    }
    pts
}

fn bounds(pts: &[Point]) -> (Point, Point) {
    pts.iter().fold((Point::new(f64::MAX, f64::MAX), Point::new(f64::MIN, f64::MIN)), |(lo, hi), p| (Point::new(lo.x.min(p.x), lo.y.min(p.y)), Point::new(hi.x.max(p.x), hi.y.max(p.y))))
}

/// The distance from `p` to the polygon's edge, negative inside.
fn signed_distance(poly: &[Point], p: Point) -> f64 {
    let n = poly.len();
    let d = (0..n).map(|i| point_seg(p, poly[i], poly[(i + 1) % n])).fold(f64::MAX, f64::min);
    if inside_polygon(poly, p) { -d } else { d }
}

/// The middle of the widest part of the outline: the centre of the biggest circle that fits in it (to about 1 % of its size).
/// Where the outline's own centre does almost as well (a rectangle, a round shape, a long bar), it is that.
pub fn anchor(shape: &Shape) -> Option<Point> {
    let pts = clean(shape);
    if pts.len() < 3 || signed_area(&pts).abs() < 1e-12 {
        return None;
    }
    let (lo, hi) = bounds(&pts);
    let depth = |p: Point| -signed_distance(&pts, p);
    let mut best = Point::new((lo.x + hi.x) / 2.0, (lo.y + hi.y) / 2.0);
    let centre = best;
    // a grid over the box, then finer ones round the best place
    let (mut hx, mut hy, mut c) = ((hi.x - lo.x) / 2.0, (hi.y - lo.y) / 2.0, centre);
    const N: i32 = 12;
    for _ in 0..5 {
        for i in -N..=N {
            for j in -N..=N {
                let p = Point::new(c.x + hx * i as f64 / N as f64, c.y + hy * j as f64 / N as f64);
                if depth(p) > depth(best) + 1e-9 {
                    best = p;
                }
            }
        }
        c = best;
        (hx, hy) = (hx / 6.0, hy / 6.0);
    }
    let d = depth(best);
    if d <= 0.0 {
        return None;
    }
    Some(if depth(centre) >= 0.9 * d { centre } else { best })
}

/// The union of `pieces` (polygons in any direction, a segment as its two points) with every segment and outline drawn `width`
/// thick, as the outlines of what is joined, biggest first, and how many holes were left out of them.
pub fn joined(pieces: &[(Vec<Point>, f64, bool)]) -> (Vec<Vec<Point>>, usize) {
    use i_overlay::core::{fill_rule::FillRule, overlay_rule::OverlayRule};
    use i_overlay::float::single::SingleFloatOverlay;
    let mut paths: Vec<Vec<[f64; 2]>> = vec![];
    for (pts, width, filled) in pieces {
        if *filled && pts.len() >= 3 {
            let mut p: Vec<[f64; 2]> = pts.iter().map(|q| [q.x, q.y]).collect();
            if signed_area(pts) < 0.0 {
                p.reverse();
            }
            paths.push(p);
        }
        if *width > 0.0 {
            paths.extend(pts.windows(2).map(|s| crate::zonefill::capsule(s[0], s[1], width / 2.0)));
            if *filled && pts.len() >= 3 {
                paths.push(crate::zonefill::capsule(pts[pts.len() - 1], pts[0], width / 2.0));
            }
        }
    }
    let none: Vec<Vec<[f64; 2]>> = vec![];
    let mut holes = 0;
    let round = |v: f64| (v * 1e5).round() / 1e5;
    let mut out: Vec<Vec<Point>> = paths
        .overlay(&none, OverlayRule::Union, FillRule::NonZero)
        .into_iter()
        .filter_map(|shape| {
            holes += shape.len().saturating_sub(1);
            let outer: Vec<Point> = shape.into_iter().next()?.iter().map(|q| Point::new(round(q[0]), round(q[1]))).collect();
            (signed_area(&outer).abs() >= MIN_AREA).then_some(outer)
        })
        .collect();
    out.sort_by(|a, b| signed_area(b).abs().total_cmp(&signed_area(a).abs()));
    (out, holes)
}
