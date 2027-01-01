//! A closed shape drawn like in a drafting program: corners, and between two corners a straight line or an arc. The shape keeps what
//! was drawn (the corners and the point each arc passes through), so it can be edited later; `flatten` gives the polygon of short
//! straight pieces that the pours, the DRC and the Gerber writer work with.

use crate::model::Point;
use crate::outline::{arc_through, rounded_rect_arcs};
use serde::{Deserialize, Serialize};

/// A corner of a shape. The piece from this corner to the next one is a straight line, or, with `arc_mid`, the arc that passes through
/// that point.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Vertex {
    pub p: Point,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub arc_mid: Option<Point>,
}

impl Vertex {
    pub fn line(p: Point) -> Vertex {
        Vertex { p, arc_mid: None }
    }
}

/// What [`Shape::soften`] makes of a corner.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Soften {
    /// An arc of the radius given.
    Round,
    /// A straight cut, the length given along each side.
    Cut,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Shape {
    pub verts: Vec<Vertex>,
}

impl Shape {
    /// A shape of straight lines through `pts`.
    pub fn from_points(pts: &[Point]) -> Shape {
        Shape { verts: pts.iter().map(|p| Vertex::line(*p)).collect() }
    }

    /// A circle (two arcs).
    pub fn circle(c: Point, r: f64) -> Shape {
        Shape {
            verts: vec![
                Vertex { p: Point::new(c.x - r, c.y), arc_mid: Some(Point::new(c.x, c.y - r)) },
                Vertex { p: Point::new(c.x + r, c.y), arc_mid: Some(Point::new(c.x, c.y + r)) },
            ],
        }
    }

    /// A rectangle with rounded corners (`radius` 0: square corners).
    pub fn rect(x0: f64, y0: f64, x1: f64, y1: f64, radius: f64) -> Shape {
        rounded_rect_arcs(x0, y0, x1, y1, radius)
    }

    /// The polygon of short straight pieces (the corners, and the points along every arc).
    pub fn flatten(&self) -> Vec<Point> {
        let n = self.verts.len();
        let mut out = Vec::with_capacity(n * 4);
        for i in 0..n {
            let v = self.verts[i];
            out.push(v.p);
            if let Some(m) = v.arc_mid {
                let next = self.verts[(i + 1) % n].p;
                if let Some(mut arc) = arc_through(v.p, m, next) {
                    arc.pop(); // the end is the next corner
                    out.extend(arc);
                }
            }
        }
        out
    }

    /// The points of the piece from corner `i` to the next one: the two corners for a line, and the points along it for an arc.
    pub fn segment_points(&self, i: usize) -> Vec<Point> {
        let n = self.verts.len();
        if n == 0 {
            return vec![];
        }
        let a = self.verts[i % n];
        let b = self.verts[(i + 1) % n].p;
        match a.arc_mid.and_then(|m| arc_through(a.p, m, b)) {
            Some(mut pts) => {
                pts.insert(0, a.p);
                pts
            }
            None => vec![a.p, b],
        }
    }

    /// The piece (the index of the corner it starts at), the point on it, and the distance of that point to `p`, for the piece nearest to `p`.
    pub fn nearest_edge(&self, p: Point) -> Option<(usize, Point, f64)> {
        let mut best: Option<(usize, Point, f64)> = None;
        for i in 0..self.verts.len() {
            for w in self.segment_points(i).windows(2) {
                let c = closest_on_segment(p, w[0], w[1]);
                let d = c.dist(p);
                if best.is_none_or(|(_, _, bd)| d < bd) {
                    best = Some((i, c, d));
                }
            }
        }
        best
    }

    /// Put a new corner on the piece `i` at `at` (a point on it): a line becomes two lines, an arc becomes two arcs on the same circle.
    pub fn insert_vertex(&mut self, i: usize, at: Point) {
        let n = self.verts.len();
        if n == 0 {
            return;
        }
        let i = i % n;
        let chain = self.segment_points(i);
        // the piece of the chain that `at` is on
        let k = chain.windows(2).enumerate().min_by(|(_, x), (_, y)| closest_on_segment(at, x[0], x[1]).dist(at).total_cmp(&closest_on_segment(at, y[0], y[1]).dist(at))).map_or(0, |(k, _)| k);
        let new = if self.verts[i].arc_mid.is_some() {
            let mut first: Vec<Point> = chain[..=k].to_vec();
            first.push(at);
            let mut second = vec![at];
            second.extend_from_slice(&chain[k + 1..]);
            self.verts[i].arc_mid = Some(polyline_middle(&first));
            Vertex { p: at, arc_mid: Some(polyline_middle(&second)) }
        } else {
            Vertex::line(at)
        };
        self.verts.insert(i + 1, new);
    }

    /// Take corner `i` away (the pieces on both sides of it become one straight line). Refused (false) when the shape would be less than a shape.
    pub fn remove_vertex(&mut self, i: usize) -> bool {
        let n = self.verts.len();
        if i >= n || n <= 2 {
            return false;
        }
        let mut next = self.clone();
        next.verts.remove(i);
        let prev = (i + n - 1) % n;
        let prev = if prev > i { prev - 1 } else { prev };
        next.verts[prev].arc_mid = None;
        if next.flatten().len() < 3 {
            return false;
        }
        *self = next;
        true
    }

    /// Moves corner `i` to `to`. The arcs on its two sides go with it, turned and scaled: each keeps its angle (a rounded corner stays
    /// round instead of swelling through a middle point left behind). Not onto a corner next to it where an arc is between them.
    pub fn move_vertex(&mut self, i: usize, to: Point) {
        let n = self.verts.len();
        if i >= n {
            return;
        }
        let was = self.verts[i].p;
        let (before, after) = ((i + n - 1) % n, (i + 1) % n);
        // the two sides: the corner its arc belongs to, and the end that stays
        let sides = [(i, self.verts[after].p), (before, self.verts[before].p)];
        if sides.iter().any(|(v, still)| self.verts[*v].arc_mid.is_some() && still.dist(to) < 1e-6) {
            return;
        }
        for (v, still) in sides {
            let Some(m) = self.verts[v].arc_mid else { continue };
            let (ox, oy, nx, ny) = (was.x - still.x, was.y - still.y, to.x - still.x, to.y - still.y);
            let len2 = ox * ox + oy * oy;
            if len2 < 1e-12 {
                continue;
            }
            // the turn and the scale that take the old chord to the new one
            let (c, d) = ((nx * ox + ny * oy) / len2, (ny * ox - nx * oy) / len2);
            let (x, y) = (m.x - still.x, m.y - still.y);
            self.verts[v].arc_mid = Some(Point::new(still.x + c * x - d * y, still.y + d * x + c * y));
        }
        self.verts[i].p = to;
    }

    /// Make the piece from corner `i` an arc that bulges outwards (a quarter of its length), to be shaped by its middle point.
    pub fn make_arc(&mut self, i: usize) {
        let n = self.verts.len();
        if n < 2 {
            return;
        }
        let (a, b) = (self.verts[i % n].p, self.verts[(i + 1) % n].p);
        let (dx, dy) = (b.x - a.x, b.y - a.y);
        // outwards: to the right of a shape that goes round counter-clockwise, to the left of one that goes round clockwise
        let side = if crate::geom::signed_area(&self.flatten()) >= 0.0 { -1.0 } else { 1.0 };
        let mid = Point::new((a.x + b.x) / 2.0 - dy * 0.25 * side, (a.y + b.y) / 2.0 + dx * 0.25 * side);
        self.verts[i % n].arc_mid = Some(mid);
    }

    /// Make the piece from corner `i` a straight line.
    pub fn make_line(&mut self, i: usize) {
        let n = self.verts.len();
        if n > 0 {
            self.verts[i % n].arc_mid = None;
        }
    }

    /// Softens corner `which` (every corner with `None`) between two straight sides: an arc of radius `size` that both sides run into
    /// smoothly, or a cut `size` along each side. Where the sides are too short it is made smaller: two corners softened at the ends
    /// of one side get half of it each. Corners beside an arc, and those that are no real bend, stay. Returns how many corners were
    /// softened and the smallest size used; `None` (and nothing changed) when there were none.
    pub fn soften(&mut self, which: Option<usize>, size: f64, how: Soften) -> Option<(usize, f64)> {
        let n = self.verts.len();
        if n < 3 || !size.is_finite() || size <= 0.0 {
            return None;
        }
        let side = |i: usize| self.verts[i].p.dist(self.verts[(i + 1) % n].p);
        // how far along its sides a corner of size 1 reaches (`None`: not a corner to soften)
        let reach: Vec<Option<f64>> = (0..n)
            .map(|i| {
                let before = (i + n - 1) % n;
                if which.is_some_and(|w| w != i) || self.verts[i].arc_mid.is_some() || self.verts[before].arc_mid.is_some() || side(i) < 1e-9 || side(before) < 1e-9 {
                    return None;
                }
                let (p, a, b) = (self.verts[i].p, self.verts[before].p, self.verts[(i + 1) % n].p);
                let cos = (((a.x - p.x) * (b.x - p.x) + (a.y - p.y) * (b.y - p.y)) / (side(before) * side(i))).clamp(-1.0, 1.0);
                let half = cos.acos() / 2.0;
                if half < 0.01 || std::f64::consts::FRAC_PI_2 - half < 0.01 {
                    return None;
                }
                Some(if how == Soften::Round { 1.0 / half.tan() } else { 1.0 })
            })
            .collect();
        let (mut out, mut count, mut least) = (vec![], 0, f64::MAX);
        for i in 0..n {
            let (before, after) = ((i + n - 1) % n, (i + 1) % n);
            let Some(k) = reach[i] else {
                out.push(self.verts[i]);
                continue;
            };
            let room = |s: usize, other: usize| if reach[other].is_some() { side(s) / 2.0 } else { side(s) };
            let t = (size * k).min(room(before, before)).min(room(i, after));
            let p = self.verts[i].p;
            let along = |q: Point, d: f64| {
                let l = p.dist(q);
                Point::new(p.x + (q.x - p.x) / l * d, p.y + (q.y - p.y) / l * d)
            };
            let (a, b) = (along(self.verts[before].p, t), along(self.verts[after].p, t));
            let used = t / k;
            let mid = (how == Soften::Round).then(|| {
                // on the line from the corner to the arc's centre, `used` short of the centre
                let m = Point::new((a.x + b.x) / 2.0, (a.y + b.y) / 2.0);
                let centre = used.hypot(t);
                along(m, centre - used)
            });
            out.push(Vertex { p: a, arc_mid: mid });
            out.push(Vertex::line(b));
            count += 1;
            least = least.min(used);
        }
        if count == 0 {
            return None;
        }
        // a side used up whole leaves a straight piece of no length
        let m = out.len();
        let keep: Vec<bool> = (0..m).map(|i| out[i].arc_mid.is_some() || out[i].p.dist(out[(i + 1) % m].p) > 1e-6).collect();
        let r6 = |p: Point| Point::new((p.x * 1e6).round() / 1e6, (p.y * 1e6).round() / 1e6);
        self.verts = out.into_iter().zip(keep).filter(|(_, k)| *k).map(|(v, _)| Vertex { p: r6(v.p), arc_mid: v.arc_mid.map(r6) }).collect();
        Some((count, least))
    }

    /// The same shape with every corner moved by `d`.
    pub fn moved(&self, d: Point) -> Shape {
        Shape { verts: self.verts.iter().map(|v| Vertex { p: Point::new(v.p.x + d.x, v.p.y + d.y), arc_mid: v.arc_mid.map(|m| Point::new(m.x + d.x, m.y + d.y)) }).collect() }
    }

    /// The shape turned a quarter turn (the way a part's `rot` counts up) about `c`.
    pub fn rotated90(&self, c: Point) -> Shape {
        let r = |p: Point| Point::new(c.x - (p.y - c.y), c.y + (p.x - c.x));
        Shape { verts: self.verts.iter().map(|v| Vertex { p: r(v.p), arc_mid: v.arc_mid.map(r) }).collect() }
    }

    /// The box round the flattened shape: (low corner, high corner).
    pub fn bounds(&self) -> Option<(Point, Point)> {
        let pts = self.flatten();
        let first = *pts.first()?;
        Some(pts.iter().fold((first, first), |(lo, hi), p| (Point::new(lo.x.min(p.x), lo.y.min(p.y)), Point::new(hi.x.max(p.x), hi.y.max(p.y)))))
    }
}

fn closest_on_segment(p: Point, a: Point, b: Point) -> Point {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let l2 = dx * dx + dy * dy;
    let t = if l2 < 1e-18 { 0.0 } else { (((p.x - a.x) * dx + (p.y - a.y) * dy) / l2).clamp(0.0, 1.0) };
    Point::new(a.x + dx * t, a.y + dy * t)
}

/// The point halfway along a chain of points.
fn polyline_middle(chain: &[Point]) -> Point {
    let total: f64 = chain.windows(2).map(|w| w[0].dist(w[1])).sum();
    let mut left = total / 2.0;
    for w in chain.windows(2) {
        let l = w[0].dist(w[1]);
        if left <= l && l > 0.0 {
            let t = left / l;
            return Point::new(w[0].x + (w[1].x - w[0].x) * t, w[0].y + (w[1].y - w[0].y) * t);
        }
        left -= l;
    }
    chain.last().copied().unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::signed_area;

    #[test]
    fn the_arcs_beside_a_corner_go_with_it() {
        // a rounded rectangle: the end of a corner's arc pulled far out; the arc is still a quarter turn, not most of a circle
        let mut s = Shape::rect(0.0, 0.0, 4.0, 2.0, 0.5);
        let v = (0..s.verts.len()).find(|&v| s.verts[v].arc_mid.is_some()).unwrap();
        let (a, b) = (s.verts[v].p, s.verts[v + 1].p);
        let bulge = |s: &Shape| {
            let (a, b, m) = (s.verts[v].p, s.verts[v + 1].p, s.verts[v].arc_mid.unwrap());
            m.dist(Point::new((a.x + b.x) / 2.0, (a.y + b.y) / 2.0)) / a.dist(b)
        };
        let was = bulge(&s);
        for to in [Point::new(a.x + 3.0, a.y - 2.0), Point::new(a.x - 1.0, a.y + 5.0)] {
            s.move_vertex(v, to);
            assert!(s.verts[v].p == to && s.verts[v + 1].p == b && (bulge(&s) - was).abs() < 1e-9);
        }
        // the other end of it goes the same way; onto the other end it does not go
        s.move_vertex(v + 1, Point::new(9.0, 9.0));
        assert!((bulge(&s) - was).abs() < 1e-9);
        let end = s.verts[v + 1].p;
        s.move_vertex(v, end);
        assert!(s.verts[v].p != end);
        // back where they were: the shape as it was
        s.move_vertex(v, a);
        s.move_vertex(v + 1, b);
        assert!((signed_area(&s.flatten()) - signed_area(&Shape::rect(0.0, 0.0, 4.0, 2.0, 0.5).flatten())).abs() < 1e-9);
    }

    #[test]
    fn corners_are_rounded_and_cut_as_far_as_the_sides_let_them() {
        let area = |s: &Shape| signed_area(&s.flatten());
        let rect = || Shape::rect(0.0, 0.0, 4.0, 2.0, 0.0);
        let lost = 1.0 - std::f64::consts::FRAC_PI_4; // of the square on the radius, at each corner
        // one corner: the arc runs into both sides at the radius from the corner
        let mut s = rect();
        assert_eq!(s.soften(Some(2), 0.5, Soften::Round), Some((1, 0.5)));
        assert_eq!(s.verts.len(), 5);
        assert!((area(&s) - (8.0 - 0.25 * lost)).abs() < 5e-3, "{}", area(&s));
        // all of them, and cut instead
        let mut s = rect();
        assert_eq!(s.soften(None, 0.5, Soften::Round), Some((4, 0.5)));
        assert!((area(&s) - (8.0 - lost)).abs() < 1e-2, "{}", area(&s));
        // (they are arcs now: nothing is left to soften)
        assert_eq!(s.soften(None, 0.2, Soften::Round), None);
        let mut s = rect();
        assert_eq!(s.soften(None, 0.5, Soften::Cut), Some((4, 0.5)));
        assert!((area(&s) - 7.5).abs() < 1e-9 && s.verts.len() == 8);
        // too big: half of the short side each, and the sides used up are gone
        let mut s = rect();
        assert!(s.soften(None, 9.0, Soften::Round).is_some_and(|(n, r)| n == 4 && (r - 1.0).abs() < 1e-9));
        assert_eq!(s.verts.len(), 6);
        assert!((area(&s) - (4.0 + std::f64::consts::PI)).abs() < 0.03, "{}", area(&s));
        // a single one may use its whole side
        let mut s = rect();
        assert_eq!(s.soften(Some(0), 9.0, Soften::Cut), Some((1, 2.0)));
        assert!((area(&s) - 6.0).abs() < 1e-9 && s.verts.len() == 4);
        // an inner corner is filled, one of 45° keeps the radius asked for, a bend that is none stays; either way round
        let l = [(0.0, 0.0), (4.0, 0.0), (4.0, 1.0), (1.0, 1.0), (1.0, 4.0), (0.0, 4.0)].map(|(x, y)| Point::new(x, y));
        for turned in [false, true] {
            let mut pts = l.to_vec();
            if turned {
                pts.reverse();
            }
            let inner = pts.iter().position(|p| *p == Point::new(1.0, 1.0)).unwrap();
            let mut s = Shape::from_points(&pts);
            s.soften(Some(inner), 0.5, Soften::Round).unwrap();
            assert!((area(&s).abs() - (7.0 + 0.25 * lost)).abs() < 5e-3, "{}", area(&s));
        }
        let mut s = Shape::from_points(&[(0.0, 0.0), (2.0, 0.0), (4.0, 0.0), (4.0, 4.0)].map(|(x, y)| Point::new(x, y)));
        assert_eq!(s.clone().soften(Some(1), 0.5, Soften::Round), None);
        s.soften(Some(0), 0.5, Soften::Round).unwrap();
        let (a, m, b) = (s.verts[0].p, s.verts[0].arc_mid.unwrap(), s.verts[1].p);
        let c = Point::new(a.x.max(b.x), 0.5);
        assert!([a, m, b].iter().all(|q| (q.dist(c) - 0.5).abs() < 1e-5), "{a:?} {m:?} {b:?}");
    }

    #[test]
    fn a_polygon_shape_flattens_to_its_corners() {
        let pts = [Point::new(0.0, 0.0), Point::new(10.0, 0.0), Point::new(10.0, 5.0), Point::new(0.0, 5.0)];
        assert_eq!(Shape::from_points(&pts).flatten(), pts.to_vec());
    }

    #[test]
    fn a_circle_flattens_to_a_round_polygon_and_keeps_its_two_corners() {
        let c = Shape::circle(Point::new(5.0, 5.0), 3.0);
        assert_eq!(c.verts.len(), 2);
        let poly = c.flatten();
        assert!(poly.len() > 20);
        assert!(poly.iter().all(|p| (p.dist(Point::new(5.0, 5.0)) - 3.0).abs() < 1e-6));
        assert!((signed_area(&poly).abs() - std::f64::consts::PI * 9.0).abs() < 0.2);
    }

    #[test]
    fn a_rounded_rectangle_keeps_arcs_between_its_straight_sides() {
        let r = Shape::rect(0.0, 0.0, 20.0, 10.0, 2.0);
        assert_eq!(r.verts.len(), 8);
        assert_eq!(r.verts.iter().filter(|v| v.arc_mid.is_some()).count(), 4);
        let area = signed_area(&r.flatten()).abs();
        assert!((area - (200.0 - (4.0 - std::f64::consts::PI) * 4.0)).abs() < 0.2, "{area}");
        // square corners: four lines
        assert_eq!(Shape::rect(0.0, 0.0, 20.0, 10.0, 0.0).verts.len(), 4);
        // the file keeps the arcs
        let again: Shape = serde_json::from_str(&serde_json::to_string(&r).unwrap()).unwrap();
        assert_eq!(again, r);
    }

    #[test]
    fn a_corner_is_put_on_a_line_and_on_an_arc_and_taken_away_again() {
        let mut sq = Shape::from_points(&[Point::new(0.0, 0.0), Point::new(10.0, 0.0), Point::new(10.0, 10.0), Point::new(0.0, 10.0)]);
        let (i, at, d) = sq.nearest_edge(Point::new(5.0, -1.0)).unwrap();
        assert_eq!((i, d), (0, 1.0));
        sq.insert_vertex(i, at);
        assert_eq!(sq.verts.len(), 5);
        assert_eq!(sq.verts[1].p, Point::new(5.0, 0.0));
        assert!(sq.remove_vertex(1));
        assert_eq!(sq.verts.len(), 4);
        // an arc (a half circle) split in two: both pieces stay on the same circle
        let mut half = Shape { verts: vec![Vertex { p: Point::new(-5.0, 0.0), arc_mid: Some(Point::new(0.0, 5.0)) }, Vertex::line(Point::new(5.0, 0.0))] };
        let (i, at, _) = half.nearest_edge(Point::new(3.6, 4.0)).unwrap();
        half.insert_vertex(i, at);
        assert_eq!(half.verts.len(), 3);
        assert!(half.verts[0].arc_mid.is_some() && half.verts[1].arc_mid.is_some());
        for v in &half.verts {
            assert!((v.p.dist(Point::new(0.0, 0.0)) - 5.0).abs() < 0.05 || v.p.y.abs() < 1e-9);
            if let Some(m) = v.arc_mid {
                assert!((m.dist(Point::new(0.0, 0.0)) - 5.0).abs() < 0.05, "the middle of a piece is on the circle: {m:?}");
            }
        }
        // a triangle cannot lose a corner
        let mut tri = Shape::from_points(&[Point::new(0.0, 0.0), Point::new(4.0, 0.0), Point::new(0.0, 4.0)]);
        assert!(!tri.remove_vertex(0) || tri.flatten().len() >= 3);
    }

    #[test]
    fn a_line_is_made_an_arc_and_back() {
        let mut sq = Shape::from_points(&[Point::new(0.0, 0.0), Point::new(10.0, 0.0), Point::new(10.0, 10.0), Point::new(0.0, 10.0)]);
        let before = signed_area_of(&sq);
        sq.make_arc(0);
        assert!(sq.verts[0].arc_mid.is_some());
        assert!(signed_area_of(&sq) > before, "the arc bulges out of the square");
        sq.make_line(0);
        assert!((signed_area_of(&sq) - before).abs() < 1e-9);
    }

    fn signed_area_of(s: &Shape) -> f64 {
        crate::geom::signed_area(&s.flatten()).abs()
    }

    #[test]
    fn moving_a_shape_moves_the_arcs_with_it() {
        let c = Shape::circle(Point::new(0.0, 0.0), 2.0).moved(Point::new(10.0, 10.0));
        assert!(c.flatten().iter().all(|p| (p.dist(Point::new(10.0, 10.0)) - 2.0).abs() < 1e-6));
    }
}
