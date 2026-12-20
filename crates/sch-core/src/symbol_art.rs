//! A library part's own drawing of its symbol (`CustomSymbol::art`): lines, rectangles, circles, arcs and words the learner
//! draws in the part form, in grid units around the part's origin (y down, before the part's turn), like the box. The pins stay
//! where the box layout puts them (`CustomSymbol::layout`): the drawing is how the part looks, the pins are how it connects.
//! With a drawing the part's standard glyph is not used; the box and the pin names can be left out.

use crate::symbol_shapes::Sh;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SymArt {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub shapes: Vec<ArtShape>,
    /// Leave the box out: the drawing is the body (the leads from the pins to the box edge stay).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub no_box: bool,
    /// Leave the pin names inside the box out (the numbers by the leads stay).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub no_names: bool,
    /// The least half width and half height of the box (grid units), to make room for the drawing; the pins spread on its sides
    /// as before (centred). 0 = as the pins need.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub min_hw: i32,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub min_hh: i32,
    /// Empty places after the last pin of each side (left, right, top, bottom): the pins of a side sit higher (or more to the left)
    /// than centred, as a KiCad symbol may have them (`PinDef::gap` is the empty places before a pin).
    #[serde(default, skip_serializing_if = "no_tail")]
    pub tail: [u8; 4],
}

fn no_tail(v: &[u8; 4]) -> bool {
    *v == [0; 4]
}

fn is_zero(v: &i32) -> bool {
    *v == 0
}

/// One piece of the drawing. Points are `[x, y]` in grid units, y down.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum ArtShape {
    /// A line through the points (two or more).
    Line { pts: Vec<[f32; 2]> },
    /// A rectangle between two corners.
    Rect { a: [f32; 2], b: [f32; 2] },
    Circle { c: [f32; 2], r: f32 },
    /// Part of a circle from the angle `from` to `to` in degrees, 0 to the right and 90 up (as on paper), anticlockwise.
    Arc { c: [f32; 2], r: f32, from: f32, to: f32 },
    /// A closed shape of corners; the side from a corner with `mid` is the arc through that point (like a pour's shape on the board).
    Poly { verts: Vec<ArtVert> },
    /// Words at `at` (their middle), `size` grid units tall (0 = the pin names' size).
    Text {
        at: [f32; 2],
        text: String,
        #[serde(default, skip_serializing_if = "is_zero_f")]
        size: f32,
    },
}

/// A corner of a `Poly`: the side from it to the next corner is straight, or the arc through `mid`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ArtVert {
    pub p: [f32; 2],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mid: Option<[f32; 2]>,
}

/// A point of a shape to drag: a corner (`k`) or the middle of the arc that starts at corner `k` (`mid`). For an arc piece, corners 0
/// and 1 are its ends and its middle sets the radius; for a circle, corner 0 (on the right) sets the radius.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Grip {
    pub k: usize,
    pub mid: bool,
}

fn is_zero_f(v: &f32) -> bool {
    *v == 0.0
}

/// The text size used when a `Text` has none (grid units).
pub const TEXT_SIZE: f32 = 0.7;

impl SymArt {
    /// Nothing drawn and nothing changed: the part draws as before.
    pub fn is_empty(&self) -> bool {
        self.shapes.is_empty() && !self.no_box && !self.no_names && self.min_hw == 0 && self.min_hh == 0
    }

    /// The lines and circles of the drawing (words are not here: `texts`).
    pub fn lines(&self) -> Vec<Sh> {
        let mut v = vec![];
        for s in &self.shapes {
            match s {
                ArtShape::Line { pts } => v.extend(pts.windows(2).map(|w| Sh::L(w[0][0], w[0][1], w[1][0], w[1][1]))),
                ArtShape::Rect { a, b } => {
                    let (x0, y0, x1, y1) = (a[0], a[1], b[0], b[1]);
                    v.extend([Sh::L(x0, y0, x1, y0), Sh::L(x1, y0, x1, y1), Sh::L(x1, y1, x0, y1), Sh::L(x0, y1, x0, y0)]);
                }
                ArtShape::Circle { c, r } => v.push(Sh::C(c[0], c[1], *r)),
                ArtShape::Arc { c, r, from, to } => {
                    let pts = arc_points(*c, *r, *from, *to);
                    v.extend(pts.windows(2).map(|w| Sh::L(w[0][0], w[0][1], w[1][0], w[1][1])));
                }
                ArtShape::Poly { .. } => {
                    let pts = s.outline();
                    v.extend(pts.windows(2).map(|w| Sh::L(w[0][0], w[0][1], w[1][0], w[1][1])));
                }
                ArtShape::Text { .. } => {}
            }
        }
        v
    }

    /// The words of the drawing: text, middle and height (grid units).
    pub fn texts(&self) -> Vec<(String, [f32; 2], f32)> {
        self.shapes
            .iter()
            .filter_map(|s| match s {
                ArtShape::Text { at, text, size } if !text.trim().is_empty() => Some((text.clone(), *at, if *size > 0.0 { *size } else { TEXT_SIZE })),
                _ => None,
            })
            .collect()
    }

    /// The box round the drawing (x0, x1, y0, y1), None when nothing is drawn. Words count as a box of their height and
    /// about 0.6 of it a letter.
    pub fn bounds(&self) -> Option<(f32, f32, f32, f32)> {
        let mut b: Option<(f32, f32, f32, f32)> = None;
        let mut add = |x0: f32, x1: f32, y0: f32, y1: f32| {
            b = Some(match b {
                None => (x0, x1, y0, y1),
                Some(o) => (o.0.min(x0), o.1.max(x1), o.2.min(y0), o.3.max(y1)),
            });
        };
        for s in &self.shapes {
            let (x0, x1, y0, y1) = s.bounds();
            add(x0, x1, y0, y1);
        }
        b
    }
}

impl ArtShape {
    /// The box round this piece (x0, x1, y0, y1).
    pub fn bounds(&self) -> (f32, f32, f32, f32) {
        let mut b = (f32::MAX, f32::MIN, f32::MAX, f32::MIN);
        let mut add = |p: [f32; 2]| b = (b.0.min(p[0]), b.1.max(p[0]), b.2.min(p[1]), b.3.max(p[1]));
        match self {
            ArtShape::Line { pts } => pts.iter().for_each(|p| add(*p)),
            ArtShape::Rect { a, b: c } => {
                add(*a);
                add(*c);
            }
            ArtShape::Circle { c, r } => {
                add([c[0] - r, c[1] - r]);
                add([c[0] + r, c[1] + r]);
            }
            ArtShape::Arc { c, r, from, to } => arc_points(*c, *r, *from, *to).into_iter().for_each(&mut add),
            ArtShape::Poly { .. } => self.outline().into_iter().for_each(&mut add),
            ArtShape::Text { at, text, size } => {
                let h = if *size > 0.0 { *size } else { TEXT_SIZE };
                let w = h * 0.6 * text.chars().count().max(1) as f32;
                add([at[0] - w / 2.0, at[1] - h / 2.0]);
                add([at[0] + w / 2.0, at[1] + h / 2.0]);
            }
        }
        if b.0 > b.1 {
            (0.0, 0.0, 0.0, 0.0)
        } else {
            b
        }
    }

    /// How far (grid units) the point `p` is from the drawn line of this piece (a word: 0 inside its box).
    pub fn distance(&self, p: [f32; 2]) -> f32 {
        let seg = |a: [f32; 2], b: [f32; 2]| {
            let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
            let len2 = dx * dx + dy * dy;
            let t = if len2 > 0.0 { (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / len2).clamp(0.0, 1.0) } else { 0.0 };
            (p[0] - a[0] - t * dx).hypot(p[1] - a[1] - t * dy)
        };
        let poly = |pts: &[[f32; 2]]| pts.windows(2).map(|w| seg(w[0], w[1])).fold(f32::MAX, f32::min);
        match self {
            ArtShape::Line { pts } => poly(pts),
            ArtShape::Rect { a, b } => poly(&[*a, [b[0], a[1]], *b, [a[0], b[1]], *a]),
            ArtShape::Circle { c, r } => ((p[0] - c[0]).hypot(p[1] - c[1]) - r).abs(),
            ArtShape::Arc { c, r, from, to } => poly(&arc_points(*c, *r, *from, *to)),
            ArtShape::Poly { .. } => poly(&self.outline()),
            ArtShape::Text { .. } => {
                let (x0, x1, y0, y1) = self.bounds();
                (x0 - p[0]).max(p[0] - x1).max(0.0).hypot((y0 - p[1]).max(p[1] - y1).max(0.0))
            }
        }
    }

    /// Moves the piece by (dx, dy).
    pub fn shift(&mut self, dx: f32, dy: f32) {
        let mv = |p: &mut [f32; 2]| {
            p[0] += dx;
            p[1] += dy;
        };
        match self {
            ArtShape::Line { pts } => pts.iter_mut().for_each(mv),
            ArtShape::Rect { a, b } => {
                mv(a);
                mv(b);
            }
            ArtShape::Circle { c, .. } | ArtShape::Arc { c, .. } => mv(c),
            ArtShape::Text { at, .. } => mv(at),
            ArtShape::Poly { verts } => {
                for v in verts {
                    mv(&mut v.p);
                    if let Some(m) = v.mid.as_mut() {
                        mv(m);
                    }
                }
            }
        }
    }

    /// A `Poly`'s line all the way round, closed (its arcs as short pieces); a line's points; a rectangle's corners, closed.
    /// Empty for the other pieces.
    pub fn outline(&self) -> Vec<[f32; 2]> {
        match self {
            ArtShape::Line { pts } => pts.clone(),
            ArtShape::Rect { a, b } => vec![*a, [b[0], a[1]], *b, [a[0], b[1]], *a],
            ArtShape::Poly { verts } => {
                let n = verts.len();
                let mut out = vec![];
                for i in 0..n {
                    out.extend(side_points(verts, i));
                    out.pop();
                }
                if let Some(f) = out.first().copied() {
                    out.push(f);
                }
                out
            }
            _ => vec![],
        }
    }

    /// The points that can be dragged, with where they are.
    pub fn grips(&self) -> Vec<(Grip, [f32; 2])> {
        let c = |k| Grip { k, mid: false };
        match self {
            ArtShape::Line { pts } => pts.iter().enumerate().map(|(k, p)| (c(k), *p)).collect(),
            ArtShape::Rect { a, b } => vec![(c(0), *a), (c(1), [b[0], a[1]]), (c(2), *b), (c(3), [a[0], b[1]])],
            ArtShape::Circle { c: o, r } => vec![(c(0), [o[0] + r, o[1]])],
            ArtShape::Arc { c: o, r, from, to } => {
                let pts = arc_points(*o, *r, *from, *to);
                let middle = pts[pts.len() / 2];
                vec![(c(0), pts[0]), (c(1), *pts.last().unwrap()), (Grip { k: 0, mid: true }, middle)]
            }
            ArtShape::Poly { verts } => verts.iter().enumerate().flat_map(|(k, v)| std::iter::once((c(k), v.p)).chain(v.mid.map(|m| (Grip { k, mid: true }, m)))).collect(),
            ArtShape::Text { .. } => vec![],
        }
    }

    /// Moves a grip to `p`.
    pub fn set_grip(&mut self, g: Grip, p: [f32; 2]) {
        let angle = |o: [f32; 2]| ((-(p[1] - o[1])).atan2(p[0] - o[0]).to_degrees().rem_euclid(360.0) * 10.0).round() / 10.0;
        match self {
            ArtShape::Line { pts } => {
                if let Some(q) = pts.get_mut(g.k) {
                    *q = p;
                }
            }
            ArtShape::Rect { a, b } => match g.k {
                0 => *a = p,
                1 => (b[0], a[1]) = (p[0], p[1]),
                2 => *b = p,
                _ => (a[0], b[1]) = (p[0], p[1]),
            },
            ArtShape::Circle { c, r } => *r = (p[0] - c[0]).hypot(p[1] - c[1]).max(0.05),
            ArtShape::Arc { c, r, from, to } => match (g.k, g.mid) {
                (_, true) => *r = (p[0] - c[0]).hypot(p[1] - c[1]).max(0.05),
                (0, _) => *from = angle(*c),
                _ => *to = angle(*c),
            },
            ArtShape::Poly { verts } => {
                if let Some(v) = verts.get_mut(g.k) {
                    if g.mid {
                        v.mid = Some(p);
                    } else {
                        v.p = p;
                    }
                }
            }
            ArtShape::Text { .. } => {}
        }
    }

    /// The side nearest `p` of a line, a rectangle or a closed shape: the corner it starts at, the point on it and how far that is.
    pub fn nearest_side(&self, p: [f32; 2]) -> Option<(usize, [f32; 2], f32)> {
        let sides: Vec<Vec<[f32; 2]>> = match self {
            ArtShape::Line { pts } => pts.windows(2).map(|w| w.to_vec()).collect(),
            ArtShape::Rect { .. } => self.outline().windows(2).map(|w| w.to_vec()).collect(),
            ArtShape::Poly { verts } => (0..verts.len()).map(|i| side_points(verts, i)).collect(),
            _ => return None,
        };
        let mut best: Option<(usize, [f32; 2], f32)> = None;
        for (i, chain) in sides.iter().enumerate() {
            for w in chain.windows(2) {
                let q = closest(p, w[0], w[1]);
                let d = (q[0] - p[0]).hypot(q[1] - p[1]);
                if best.is_none_or(|b| d < b.2) {
                    best = Some((i, q, d));
                }
            }
        }
        best
    }

    /// A rectangle as the same closed shape of four corners (to put a corner on it or make a side an arc).
    fn as_poly(&mut self) {
        if let ArtShape::Rect { .. } = self {
            let o = self.outline();
            *self = ArtShape::Poly { verts: o[..4].iter().map(|p| ArtVert { p: *p, mid: None }).collect() };
        }
    }

    /// Puts a corner on the side nearest `p` (a line gets a point, a rectangle becomes a closed shape); returns the new corner.
    pub fn insert_corner(&mut self, p: [f32; 2]) -> Option<usize> {
        self.as_poly();
        let (i, at, _) = self.nearest_side(p)?;
        match self {
            ArtShape::Line { pts } => {
                pts.insert(i + 1, at);
                Some(i + 1)
            }
            ArtShape::Poly { verts } => {
                let new = match verts[i].mid {
                    Some(_) => {
                        // an arc becomes two arcs on the same circle
                        let chain = side_points(verts, i);
                        let k = chain.windows(2).enumerate().min_by(|x, y| {
                            let d = |w: &[[f32; 2]]| {
                                let q = closest(at, w[0], w[1]);
                                (q[0] - at[0]).hypot(q[1] - at[1])
                            };
                            d(x.1).total_cmp(&d(y.1))
                        });
                        let k = k.map_or(0, |(k, _)| k);
                        let mut first = chain[..=k].to_vec();
                        first.push(at);
                        let mut second = vec![at];
                        second.extend_from_slice(&chain[k + 1..]);
                        verts[i].mid = Some(middle_of(&first));
                        ArtVert { p: at, mid: Some(middle_of(&second)) }
                    }
                    None => ArtVert { p: at, mid: None },
                };
                verts.insert(i + 1, new);
                Some(i + 1)
            }
            _ => None,
        }
    }

    /// Takes corner `k` away (a line keeps two points at least, a closed shape three). False when it cannot.
    pub fn remove_corner(&mut self, k: usize) -> bool {
        match self {
            ArtShape::Line { pts } if pts.len() > 2 && k < pts.len() => {
                pts.remove(k);
                true
            }
            ArtShape::Poly { verts } if verts.len() > 3 && k < verts.len() => {
                let n = verts.len();
                verts.remove(k);
                let prev = (k + n - 1) % n;
                let prev = if prev > k { prev - 1 } else { prev };
                verts[prev].mid = None;
                true
            }
            _ => false,
        }
    }

    /// Makes the side from corner `k` of a rectangle or a closed shape an arc bulging outwards (a quarter of its length), or straight.
    pub fn set_side_arc(&mut self, k: usize, arc: bool) {
        self.as_poly();
        let ArtShape::Poly { verts } = self else { return };
        let n = verts.len();
        if n < 2 {
            return;
        }
        let k = k % n;
        if !arc {
            verts[k].mid = None;
            return;
        }
        let (a, b) = (verts[k].p, verts[(k + 1) % n].p);
        let m = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let mut nrm = [-dy * 0.25, dx * 0.25];
        // outwards: away from the middle of the corners
        let c = verts.iter().fold([0.0, 0.0], |s, v| [s[0] + v.p[0] / n as f32, s[1] + v.p[1] / n as f32]);
        if (m[0] - c[0]) * nrm[0] + (m[1] - c[1]) * nrm[1] < 0.0 {
            nrm = [-nrm[0], -nrm[1]];
        }
        verts[k].mid = Some([m[0] + nrm[0], m[1] + nrm[1]]);
    }
}

/// The nearest point to `p` on the piece `a`-`b`.
fn closest(p: [f32; 2], a: [f32; 2], b: [f32; 2]) -> [f32; 2] {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let len2 = dx * dx + dy * dy;
    let t = if len2 > 0.0 { (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / len2).clamp(0.0, 1.0) } else { 0.0 };
    [a[0] + t * dx, a[1] + t * dy]
}

/// The point half way along a line of points.
fn middle_of(pts: &[[f32; 2]]) -> [f32; 2] {
    let len: f32 = pts.windows(2).map(|w| (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1])).sum();
    let mut left = len / 2.0;
    for w in pts.windows(2) {
        let l = (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]);
        if l >= left && l > 0.0 {
            let t = left / l;
            return [w[0][0] + t * (w[1][0] - w[0][0]), w[0][1] + t * (w[1][1] - w[0][1])];
        }
        left -= l;
    }
    pts.last().copied().unwrap_or([0.0, 0.0])
}

/// The points of the side from corner `i` of a closed shape to the next corner: both corners, and the points along it for an arc.
fn side_points(verts: &[ArtVert], i: usize) -> Vec<[f32; 2]> {
    let n = verts.len();
    if n == 0 {
        return vec![];
    }
    let (a, b) = (verts[i % n], verts[(i + 1) % n].p);
    match a.mid.and_then(|m| arc_through(a.p, m, b)) {
        Some(pts) => pts,
        None => vec![a.p, b],
    }
}

/// The points along the arc from `a` through `m` to `b` (None when the three are on one line).
pub fn arc_through(a: [f32; 2], m: [f32; 2], b: [f32; 2]) -> Option<Vec<[f32; 2]>> {
    let d = 2.0 * (a[0] * (m[1] - b[1]) + m[0] * (b[1] - a[1]) + b[0] * (a[1] - m[1]));
    if d.abs() < 1e-6 {
        return None;
    }
    let sq = |p: [f32; 2]| p[0] * p[0] + p[1] * p[1];
    let ux = (sq(a) * (m[1] - b[1]) + sq(m) * (b[1] - a[1]) + sq(b) * (a[1] - m[1])) / d;
    let uy = (sq(a) * (b[0] - m[0]) + sq(m) * (a[0] - b[0]) + sq(b) * (m[0] - a[0])) / d;
    let r = (a[0] - ux).hypot(a[1] - uy);
    let ang = |p: [f32; 2]| (p[1] - uy).atan2(p[0] - ux);
    let tau = std::f32::consts::TAU;
    let (ta, tm, tb) = (ang(a), ang(m), ang(b));
    let ccw = |t: f32| (t - ta).rem_euclid(tau);
    // the way round from a to b that passes m
    let sweep = if ccw(tm) < ccw(tb) { ccw(tb) } else { ccw(tb) - tau };
    let n = ((sweep.abs().to_degrees() / 10.0).ceil() as usize).max(2);
    let mut pts: Vec<[f32; 2]> = (0..=n).map(|i| {
        let t = ta + sweep * i as f32 / n as f32;
        [ux + r * t.cos(), uy + r * t.sin()]
    }).collect();
    // the ends exactly on the corners
    pts[0] = a;
    *pts.last_mut().unwrap() = b;
    Some(pts)
}

/// The points along an arc (degrees, 0 right, 90 up on paper = -y here, anticlockwise from `from` to `to`).
pub fn arc_points(c: [f32; 2], r: f32, from: f32, to: f32) -> Vec<[f32; 2]> {
    let mut sweep = to - from;
    while sweep <= 0.0 {
        sweep += 360.0;
    }
    let sweep = sweep.min(360.0);
    let n = ((sweep / 10.0).ceil() as usize).max(2);
    (0..=n)
        .map(|i| {
            let a = (from + sweep * i as f32 / n as f32).to_radians();
            [c[0] + r * a.cos(), c[1] - r * a.sin()]
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_arc_goes_anticlockwise_with_up_as_on_paper() {
        let p = arc_points([0.0, 0.0], 1.0, 0.0, 90.0);
        assert!((p[0][0] - 1.0).abs() < 1e-5 && p[0][1].abs() < 1e-5);
        let last = p.last().unwrap();
        // 90 degrees is up: -y on the sheet
        assert!(last[0].abs() < 1e-5 && (last[1] + 1.0).abs() < 1e-5, "{last:?}");
        // from 270 to 90 goes round through 0 (the right half)
        assert!(arc_points([0.0, 0.0], 1.0, 270.0, 90.0).iter().all(|p| p[0] > -1e-5));
    }

    #[test]
    fn shapes_are_found_moved_and_bounded() {
        let mut s = ArtShape::Rect { a: [-1.0, -1.0], b: [1.0, 1.0] };
        assert!(s.distance([1.0, 0.0]) < 1e-6);
        assert!((s.distance([0.0, 0.0]) - 1.0).abs() < 1e-6, "the middle of a rectangle is not on its line");
        s.shift(2.0, 0.0);
        assert_eq!(s.bounds(), (1.0, 3.0, -1.0, 1.0));
        let t = ArtShape::Text { at: [0.0, 0.0], text: "K".into(), size: 0.0 };
        assert_eq!(t.distance([0.1, 0.1]), 0.0);
        let art = SymArt { shapes: vec![s, t], ..Default::default() };
        assert_eq!(art.lines().len(), 4);
        assert_eq!(art.texts().len(), 1);
        let b = art.bounds().unwrap();
        assert!(b.0 < 0.0 && b.1 == 3.0);
    }

    /// The corners of the shapes are dragged, put on a side and taken away; a rectangle becomes a closed shape when it needs to.
    #[test]
    fn corners_are_edited_like_a_pour() {
        let mut s = ArtShape::Rect { a: [-1.0, -1.0], b: [1.0, 1.0] };
        assert_eq!(s.grips().len(), 4);
        s.set_grip(Grip { k: 2, mid: false }, [2.0, 1.0]);
        assert_eq!(s, ArtShape::Rect { a: [-1.0, -1.0], b: [2.0, 1.0] });
        // a corner on the bottom side (y = 1): the rectangle becomes a shape of five corners
        assert_eq!(s.insert_corner([0.0, 1.1]), Some(3));
        let ArtShape::Poly { verts } = &s else { panic!("{s:?}") };
        assert_eq!(verts.len(), 5);
        assert_eq!(verts[3].p, [0.0, 1.0]);
        assert!(s.remove_corner(3));
        // the right side an arc: it bulges outwards, past x = 2, and gets a middle to drag
        s.set_side_arc(1, true);
        let (_, x1, _, _) = s.bounds();
        assert!(x1 > 2.2, "{x1}");
        assert!(s.grips().iter().any(|(g, _)| g.mid));
        // a corner on the arc keeps both halves arcs on the same circle
        let k = s.insert_corner([x1, 0.0]).unwrap();
        let ArtShape::Poly { verts } = &s else { panic!() };
        assert!(verts[k - 1].mid.is_some() && verts[k].mid.is_some());
        assert!((verts[k].p[0] - x1).abs() < 0.05, "{:?}", verts[k].p);
        // a closed shape keeps three corners at least
        let mut t = ArtShape::Poly { verts: vec![ArtVert { p: [0.0, 0.0], mid: None }, ArtVert { p: [1.0, 0.0], mid: None }, ArtVert { p: [0.0, 1.0], mid: None }] };
        assert!(!t.remove_corner(0));
        // a line's points
        let mut l = ArtShape::Line { pts: vec![[0.0, 0.0], [2.0, 0.0]] };
        assert_eq!(l.insert_corner([1.0, 0.2]), Some(1));
        assert!(l.remove_corner(1));
        assert!(!l.remove_corner(0));
        // an arc's ends turn it, its middle sets the radius; a circle's grip sets its radius
        let mut a = ArtShape::Arc { c: [0.0, 0.0], r: 1.0, from: 0.0, to: 180.0 };
        a.set_grip(Grip { k: 1, mid: false }, [0.0, 2.0]);
        a.set_grip(Grip { k: 0, mid: true }, [0.0, -3.0]);
        assert_eq!(a, ArtShape::Arc { c: [0.0, 0.0], r: 3.0, from: 0.0, to: 270.0 });
        let mut c = ArtShape::Circle { c: [1.0, 1.0], r: 1.0 };
        c.set_grip(Grip { k: 0, mid: false }, [1.0, 4.0]);
        assert_eq!(c, ArtShape::Circle { c: [1.0, 1.0], r: 3.0 });
        t.shift(1.0, 0.0);
        assert_eq!(t.outline().len(), 4);
    }

    #[test]
    fn the_json_names_each_shape() {
        let art = SymArt { shapes: vec![ArtShape::Circle { c: [0.0, 0.0], r: 1.0 }], no_box: true, ..Default::default() };
        let j = serde_json::to_string(&art).unwrap();
        assert_eq!(j, r#"{"shapes":[{"type":"circle","c":[0.0,0.0],"r":1.0}],"no_box":true}"#);
        assert_eq!(serde_json::from_str::<SymArt>(&j).unwrap(), art);
    }
}
