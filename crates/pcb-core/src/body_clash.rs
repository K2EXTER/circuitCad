//! Parts whose bodies run into each other in 3D (`body_clashes`): the shapes the 3D view draws are compared as solids, so a low part
//! under a module on its sockets, or a wire bent over a resistor, is let pass where a check of the outlines from above would not.
//! For boards whose parts are close together and stand up (the prototype tab's hand-built boards).

use crate::case_model::{inside, prism, segment_at, tri_bounds, Tri};
use crate::model::Board;
use crate::model3d::{part_boxes, part_meshes, BodyShape};

/// Two parts that cannot both be where they are.
#[derive(Clone, Debug, PartialEq)]
pub struct BodyClash {
    pub a: String,
    pub b: String,
    /// How far one of them has to move along the board to come free, the shortest way found (mm).
    pub move_by: f64,
    /// The way `b` has to move for that (a unit vector, board's frame).
    pub way: (f64, f64),
    /// The heights where they meet (mm, z = 0 at the board's bottom face).
    pub z: (f64, f64),
}

/// Farther than this is not looked for: the parts are simply in one place.
const MOVE_MAX: f64 = 12.0;
/// Directions tried for the way out.
const WAYS: usize = 16;

/// A closed shape: its triangles and the box round them.
struct Solid {
    tris: Vec<Tri>,
    lo: [f64; 3],
    hi: [f64; 3],
}

impl Solid {
    fn new(tris: Vec<Tri>) -> Option<Solid> {
        let (lo, hi) = tri_bounds(&tris)?;
        Some(Solid { tris, lo, hi })
    }
}

/// A box as triangles.
fn block(lo: [f64; 3], hi: [f64; 3]) -> Vec<Tri> {
    let c = |k: usize| [if k & 1 == 0 { lo[0] } else { hi[0] }, if k & 2 == 0 { lo[1] } else { hi[1] }, if k & 4 == 0 { lo[2] } else { hi[2] }];
    let quads = [[0, 1, 3, 2], [4, 5, 7, 6], [0, 1, 5, 4], [2, 3, 7, 6], [0, 2, 6, 4], [1, 3, 7, 5]];
    quads.iter().flat_map(|q| [[c(q[0]), c(q[1]), c(q[2])], [c(q[0]), c(q[2]), c(q[3])]]).collect()
}

/// The shapes of every part, by its index.
fn solids(board: &Board) -> Vec<Vec<Solid>> {
    let mut out: Vec<Vec<Solid>> = board.parts.iter().map(|_| vec![]).collect();
    for b in part_boxes(board) {
        let tris = match b.shape {
            BodyShape::Box => block(b.lo, b.hi),
            BodyShape::Cylinder(axis) => prism(b.lo, b.hi, axis as usize),
        };
        out[b.part].extend(Solid::new(tris));
    }
    for m in part_meshes(board) {
        out[m.part].extend(Solid::new(m.mesh.triangles.iter().map(|t| t.map(|i| m.mesh.vertices[i as usize].map(f64::from))).collect()));
    }
    out
}

/// A slice of a part's body: the heights it is between, and the corners of what it covers there (mm, seen from above).
pub type SlabPoints = ((f64, f64), Vec<(f64, f64)>);
/// How high a slice is (mm).
const SLICE: f64 = 1.0;

/// Each part's body in slices a millimetre high, each with the points its surface passes at those heights (their hull is what it takes
/// there): for a placement that looks at the room over the board without comparing the solids.
pub fn part_slabs(board: &Board) -> Vec<Vec<SlabPoints>> {
    let slice = |s: &Solid, z0: f64, z1: f64| -> Vec<(f64, f64)> {
        let mut pts = vec![];
        for t in &s.tris {
            for k in 0..3 {
                let (p, q) = (t[k], t[(k + 1) % 3]);
                if p[2] >= z0 && p[2] <= z1 {
                    pts.push((p[0], p[1]));
                }
                for z in [z0, z1] {
                    if (p[2] - z) * (q[2] - z) < 0.0 {
                        let f = (z - p[2]) / (q[2] - p[2]);
                        pts.push((p[0] + (q[0] - p[0]) * f, p[1] + (q[1] - p[1]) * f));
                    }
                }
            }
        }
        pts
    };
    solids(board)
        .iter()
        .map(|v| {
            v.iter()
                .flat_map(|s| {
                    let n = ((s.hi[2] - s.lo[2]) / SLICE).ceil().max(1.0) as usize;
                    let h = (s.hi[2] - s.lo[2]) / n as f64;
                    (0..n).map(move |i| (s.lo[2] + h * i as f64, s.lo[2] + h * (i + 1) as f64)).map(move |(a, b)| ((a, b), slice(s, a, b)))
                })
                .filter(|(_, p)| !p.is_empty())
                .collect()
        })
        .collect()
}

/// Whether the boxes meet with `b` moved by `d`.
fn boxes_meet(a: ([f64; 3], [f64; 3]), b: ([f64; 3], [f64; 3]), d: [f64; 3]) -> bool {
    (0..3).all(|i| a.0[i] < b.1[i] + d[i] && b.0[i] + d[i] < a.1[i])
}

/// Where the two shapes cross with `b` moved by `d`: the heights between which their surfaces meet, None when they are apart. With
/// `first` only whether they do (the first crossing found).
fn meet(a: &Solid, b: &Solid, d: [f64; 3], first: bool) -> Option<(f64, f64)> {
    if !boxes_meet((a.lo, a.hi), (b.lo, b.hi), d) {
        return None;
    }
    // only the triangles in the room both take
    let lo: [f64; 3] = std::array::from_fn(|i| a.lo[i].max(b.lo[i] + d[i]));
    let hi: [f64; 3] = std::array::from_fn(|i| a.hi[i].min(b.hi[i] + d[i]));
    let near = |ts: &[Tri], by: [f64; 3]| -> Vec<(Tri, [f64; 3], [f64; 3])> {
        ts.iter()
            .filter_map(|t| {
                let t: Tri = t.map(|p| std::array::from_fn(|i| p[i] + by[i]));
                let (l, h) = tri_bounds(std::slice::from_ref(&t))?;
                (0..3).all(|i| l[i] <= hi[i] && h[i] >= lo[i]).then_some((t, l, h))
            })
            .collect()
    };
    let (ta, tb) = (near(&a.tris, [0.0; 3]), near(&b.tris, d));
    let mut z: Option<(f64, f64)> = None;
    for (t, l, h) in &ta {
        for (u, m, n) in &tb {
            if (0..3).any(|i| l[i] > n[i] || m[i] > h[i]) {
                continue;
            }
            for k in 0..3 {
                for (p, q, on) in [(t[k], t[(k + 1) % 3], u), (u[k], u[(k + 1) % 3], t)] {
                    if let Some(f) = segment_at(p, q, on) {
                        let at = p[2] + (q[2] - p[2]) * f;
                        z = Some(z.map_or((at, at), |r| (r.0.min(at), r.1.max(at))));
                        if first {
                            return z;
                        }
                    }
                }
            }
        }
    }
    // one wholly inside the other
    z.or_else(|| {
        let moved: [f64; 3] = std::array::from_fn(|i| b.tris[0][0][i] + d[i]);
        let back: [f64; 3] = std::array::from_fn(|i| a.tris[0][0][i] - d[i]);
        (inside(&a.tris, moved) || inside(&b.tris, back)).then_some((lo[2], hi[2]))
    })
}

/// The parts that run into each other, nearest to free last. Those that come free within `slack` mm are let pass (leads give, and the
/// sizes are not exact).
pub fn body_clashes(board: &Board, slack: f64) -> Vec<BodyClash> {
    let all = solids(board);
    let whole: Vec<Option<([f64; 3], [f64; 3])>> = all
        .iter()
        .map(|v| v.iter().map(|s| (s.lo, s.hi)).reduce(|a, b| (std::array::from_fn(|i| a.0[i].min(b.0[i])), std::array::from_fn(|i| a.1[i].max(b.1[i])))))
        .collect();
    // (a hair off the grid: faces in one plane do not cross)
    let hair = [0.0113, 0.0071, 0.0037];
    let mut out = vec![];
    for i in 0..all.len() {
        for j in i + 1..all.len() {
            let (Some(a), Some(b)) = (whole[i], whole[j]) else { continue };
            if !boxes_meet(a, b, hair) {
                continue;
            }
            let hits = |d: [f64; 3]| all[i].iter().any(|s| all[j].iter().any(|t| meet(s, t, d, true).is_some()));
            if !hits(hair) {
                continue;
            }
            let mut best = (MOVE_MAX, (0.0, 0.0));
            for w in 0..WAYS {
                let (y, x) = (std::f64::consts::TAU * w as f64 / WAYS as f64).sin_cos();
                let by = |t: f64| [hair[0] + x * t, hair[1] + y * t, hair[2]];
                // (not free by the best so far: this way is no shorter)
                if hits(by(best.0)) {
                    continue;
                }
                let (mut held, mut free) = (0.0, best.0);
                while free - held > 0.1 {
                    let t = (held + free) / 2.0;
                    if hits(by(t)) { held = t } else { free = t }
                }
                best = (free, (x, y));
            }
            if best.0 <= slack {
                continue;
            }
            let z = all[i].iter().flat_map(|s| all[j].iter().filter_map(move |t| meet(s, t, hair, false))).reduce(|a, b| (a.0.min(b.0), a.1.max(b.1))).unwrap_or_default();
            out.push(BodyClash { a: board.parts[i].refdes.clone(), b: board.parts[j].refdes.clone(), move_by: best.0, way: best.1, z });
        }
    }
    out.sort_by(|a, b| b.move_by.total_cmp(&a.move_by));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mesh::Mesh3d;
    use crate::model::{Part, Point, Side};

    fn put(b: &mut Board, refdes: &str, at: (f64, f64), make: impl Fn(&mut Mesh3d)) {
        let mut m = Mesh3d::default();
        make(&mut m);
        b.models3d.insert(refdes.into(), m);
        b.parts.push(Part { refdes: refdes.into(), value: String::new(), footprint: refdes.into(), pos: Point::new(at.0, at.1), rot: 0, side: Side::Top });
    }

    const UP: [f64; 3] = [0.0, 0.0, 1.0];
    const X: [f64; 3] = [1.0, 0.0, 0.0];

    fn can(m: &mut Mesh3d) {
        m.add_turned([0.0; 3], UP, &[(0.0, 0.0), (0.0, 2.5), (11.0, 2.5), (11.0, 0.0)], 32, |_, _| [0; 3]);
    }

    /// Two round cans 4 mm apart run 1 mm into each other; corner to corner of their boxes they are apart, and so is a low part
    /// under a table.
    #[test]
    fn solids_are_compared_and_not_their_boxes() {
        let mut b = Board::new("t", 60.0, 60.0);
        put(&mut b, "C1", (10.0, 10.0), can);
        put(&mut b, "C2", (14.0, 10.0), can);
        put(&mut b, "C3", (14.0, 14.9), can);
        let found = body_clashes(&b, 0.3);
        assert_eq!(found.len(), 1, "{found:?}");
        let c = &found[0];
        assert!((c.a.as_str(), c.b.as_str()) == ("C1", "C2") && (c.move_by - 1.0).abs() < 0.15 && c.way.0 > 0.9, "{c:?}");
        assert!(c.z.0 < 2.0 && c.z.1 > 12.0, "{c:?}");
        assert!(body_clashes(&b, 1.2).is_empty(), "let pass within the slack");

        let mut b = Board::new("t", 60.0, 60.0);
        put(&mut b, "U1", (20.0, 20.0), |m| {
            for s in [-1.0, 1.0] {
                m.add_block([0.0, s * 8.0, 0.0], X, (20.0, 1.2), 8.5, [0; 3]);
            }
            m.add_block([0.0, 0.0, 8.5], X, (20.0, 10.0), 1.5, [0; 3]);
        });
        put(&mut b, "R1", (20.0, 20.0), |m| m.add_block([0.0; 3], X, (3.0, 1.2), 2.5, [0; 3]));
        assert!(body_clashes(&b, 0.3).is_empty());
        put(&mut b, "C1", (27.0, 20.0), can);
        let found = body_clashes(&b, 0.3);
        assert_eq!(found.iter().map(|c| (c.a.as_str(), c.b.as_str())).collect::<Vec<_>>(), [("U1", "C1")]);
        assert!(found[0].z.0 > 9.0, "{found:?}");
    }

    /// A part wholly inside another one is found too, and two alike in one place.
    #[test]
    fn a_part_inside_another_is_found() {
        let mut b = Board::new("t", 60.0, 60.0);
        put(&mut b, "A", (20.0, 20.0), |m| m.add_block([0.0; 3], X, (5.0, 5.0), 10.0, [0; 3]));
        put(&mut b, "B", (20.0, 20.0), |m| m.add_block([0.0, 0.0, 3.0], X, (1.0, 1.0), 2.0, [0; 3]));
        put(&mut b, "C", (40.0, 20.0), can);
        put(&mut b, "D", (40.0, 20.0), can);
        let found = body_clashes(&b, 0.3);
        assert_eq!(found.len(), 2, "{found:?}");
        assert!(found.iter().all(|c| c.move_by > 4.5), "{found:?}");
    }
}
