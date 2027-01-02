//! Simple solids added to a `Mesh3d` in any direction (the 3D view of a board built by hand: wires, leads, solder, bodies lying at a
//! slant): a round wire along a path, a turned body (can, dome, disc, cone) and a block.

use crate::mesh::Mesh3d;

pub type V3 = [f64; 3];

pub fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

pub fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

pub fn scale(a: V3, k: f64) -> V3 {
    [a[0] * k, a[1] * k, a[2] * k]
}

pub fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

pub fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

/// The unit vector along `a` (`None` when it has no length).
pub fn unit(a: V3) -> Option<V3> {
    let l = dot(a, a).sqrt();
    (l > 1e-9).then(|| scale(a, 1.0 / l))
}

/// Two unit vectors square to the unit vector `d` and to each other, `u × v = d`.
fn square_to(d: V3) -> (V3, V3) {
    let helper = if d[2].abs() < 0.9 { [0.0, 0.0, 1.0] } else { [1.0, 0.0, 0.0] };
    let u = unit(cross(helper, d)).unwrap_or([1.0, 0.0, 0.0]);
    (u, cross(d, u))
}

/// The path with each of its corners rounded: cut `radius` before and after the corner (less on a short leg) and joined by a curve.
pub fn rounded(path: &[V3], radius: f64) -> Vec<V3> {
    let mut out: Vec<V3> = vec![];
    for (i, &p) in path.iter().enumerate() {
        if i == 0 || i + 1 == path.len() {
            out.push(p);
            continue;
        }
        let (before, after) = (sub(path[i - 1], p), sub(path[i + 1], p));
        let (Some(a), Some(b)) = (unit(before), unit(after)) else { continue };
        let cut = radius.min(dot(before, before).sqrt() * 0.49).min(dot(after, after).sqrt() * 0.49);
        let (from, to) = (add(p, scale(a, cut)), add(p, scale(b, cut)));
        const N: usize = 4;
        for k in 0..=N {
            let t = k as f64 / N as f64;
            let (x, y, z) = ((1.0 - t) * (1.0 - t), 2.0 * t * (1.0 - t), t * t);
            out.push(add(add(scale(from, x), scale(p, y)), scale(to, z)));
        }
    }
    out
}

impl Mesh3d {
    /// The palette's index of a colour (added when new; the last one when the palette is full).
    fn colour_index(&mut self, c: [u8; 3]) -> u8 {
        if let Some(i) = self.palette.iter().position(|p| *p == c) {
            return i as u8;
        }
        if self.palette.len() <= u8::MAX as usize {
            self.palette.push(c);
        }
        (self.palette.len() - 1) as u8
    }

    fn corner(&mut self, p: V3) -> u32 {
        self.vertices.push(p.map(|x| x as f32));
        (self.vertices.len() - 1) as u32
    }

    fn face(&mut self, t: [u32; 3], c: u8) {
        self.triangles.push(t);
        self.tri_color.push(c);
    }

    /// Adds a round wire of radius `r` along `path`, its ends flat. The corners are mitred (round the path first: `rounded`).
    pub fn add_tube(&mut self, path: &[V3], r: f64, colour: [u8; 3], sides: usize) {
        // points on top of each other have no direction
        let mut pts: Vec<V3> = vec![];
        for &p in path {
            if pts.last().is_none_or(|q| unit(sub(p, *q)).is_some()) {
                pts.push(p);
            }
        }
        if pts.len() < 2 {
            return;
        }
        let dirs: Vec<V3> = pts.windows(2).map(|w| unit(sub(w[1], w[0])).unwrap_or([0.0, 0.0, 1.0])).collect();
        let c = self.colour_index(colour);
        let (mut u, mut v) = square_to(dirs[0]);
        let mut rings: Vec<Vec<u32>> = vec![];
        for (i, &p) in pts.iter().enumerate() {
            let before = dirs[i.saturating_sub(1)];
            let after = dirs[i.min(dirs.len() - 1)];
            // the plane that halves the corner; the ring is the wire cut by it
            let n = unit(add(before, after)).unwrap_or(before);
            let slant = dot(before, n).max(0.2);
            rings.push(
                (0..sides)
                    .map(|k| {
                        let (s, co) = (k as f64 / sides as f64 * std::f64::consts::TAU).sin_cos();
                        let q = add(scale(u, r * co), scale(v, r * s));
                        self.corner(add(p, sub(q, scale(before, dot(q, n) / slant))))
                    })
                    .collect(),
            );
            // the frame carried over to the next leg without twisting: u turned with the wire
            let turned = sub(u, scale(add(before, after), dot(u, after) / (1.0 + dot(before, after)).max(1e-6)));
            if let Some(t) = unit(sub(turned, scale(after, dot(turned, after)))) {
                u = t;
                v = cross(after, u);
            }
        }
        for w in rings.windows(2) {
            for k in 0..sides {
                let j = (k + 1) % sides;
                self.face([w[0][k], w[0][j], w[1][j]], c);
                self.face([w[0][k], w[1][j], w[1][k]], c);
            }
        }
        let (first, last) = (rings[0].clone(), rings[rings.len() - 1].clone());
        for k in 1..sides - 1 {
            self.face([first[0], first[k + 1], first[k]], c);
            self.face([last[0], last[k], last[k + 1]], c);
        }
    }

    /// Adds a body turned round `axis` from `base`: `profile` is (how far along the axis, radius), from one end to the other; an end
    /// with a radius is closed flat. `colour` paints each facet by the step of the profile it belongs to and the way it faces.
    pub fn add_turned(&mut self, base: V3, axis: V3, profile: &[(f64, f64)], sides: usize, colour: impl Fn(usize, V3) -> [u8; 3]) {
        let Some(axis) = unit(axis) else { return };
        let (u, v) = square_to(axis);
        let way = |k: f64| {
            let (s, c) = (k / sides as f64 * std::f64::consts::TAU).sin_cos();
            add(scale(u, c), scale(v, s))
        };
        let rings: Vec<Vec<u32>> = profile
            .iter()
            .map(|&(a, r)| {
                let c = add(base, scale(axis, a));
                if r < 1e-9 { vec![self.corner(c)] } else { (0..sides).map(|k| self.corner(add(c, scale(way(k as f64), r)))).collect() }
            })
            .collect();
        for (i, w) in rings.windows(2).enumerate() {
            for k in 0..sides {
                let j = (k + 1) % sides;
                let c = self.colour_index(colour(i, way(k as f64 + 0.5)));
                match (w[0].len() > 1, w[1].len() > 1) {
                    (true, true) => {
                        self.face([w[0][k], w[0][j], w[1][j]], c);
                        self.face([w[0][k], w[1][j], w[1][k]], c);
                    }
                    (true, false) => self.face([w[0][k], w[0][j], w[1][0]], c),
                    (false, true) => self.face([w[0][0], w[1][j], w[1][k]], c),
                    (false, false) => {}
                }
            }
        }
        for (ring, i, flip) in [(rings.first(), 0, true), (rings.last(), profile.len().saturating_sub(2), false)] {
            let Some(ring) = ring.filter(|r| r.len() > 1) else { continue };
            let c = self.colour_index(colour(i, axis));
            for k in 1..sides - 1 {
                self.face(if flip { [ring[0], ring[k + 1], ring[k]] } else { [ring[0], ring[k], ring[k + 1]] }, c);
            }
        }
    }

    /// Adds a cylinder from `a` to `b`.
    pub fn add_rod(&mut self, a: V3, b: V3, r: f64, colour: [u8; 3], sides: usize) {
        let d = sub(b, a);
        self.add_turned(a, d, &[(0.0, r), (dot(d, d).sqrt(), r)], sides, |_, _| colour);
    }

    /// Adds a block standing on `base` (the middle of its foot): half its length along the unit vector `along` (level), half its width
    /// across it, and its height up.
    pub fn add_block(&mut self, base: V3, along: V3, half: (f64, f64), height: f64, colour: [u8; 3]) {
        let across = cross([0.0, 0.0, 1.0], along);
        let c = self.colour_index(colour);
        // each face with corners of its own; counter-clockwise from outside
        let at = |x: f64, y: f64, z: f64| add(add(base, scale(along, x * half.0)), add(scale(across, y * half.1), [0.0, 0.0, z * height]));
        for q in [
            [(-1.0, -1.0, 1.0), (1.0, -1.0, 1.0), (1.0, 1.0, 1.0), (-1.0, 1.0, 1.0)],
            [(-1.0, -1.0, 0.0), (-1.0, 1.0, 0.0), (1.0, 1.0, 0.0), (1.0, -1.0, 0.0)],
            [(-1.0, -1.0, 0.0), (1.0, -1.0, 0.0), (1.0, -1.0, 1.0), (-1.0, -1.0, 1.0)],
            [(1.0, -1.0, 0.0), (1.0, 1.0, 0.0), (1.0, 1.0, 1.0), (1.0, -1.0, 1.0)],
            [(1.0, 1.0, 0.0), (-1.0, 1.0, 0.0), (-1.0, 1.0, 1.0), (1.0, 1.0, 1.0)],
            [(-1.0, 1.0, 0.0), (-1.0, -1.0, 0.0), (-1.0, -1.0, 1.0), (-1.0, 1.0, 1.0)],
        ] {
            let i = q.map(|(x, y, z)| self.corner(at(x, y, z)));
            self.face([i[0], i[1], i[2]], c);
            self.face([i[0], i[2], i[3]], c);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every solid faces outwards and holds the volume it should (a wire's corners take nothing away and add nothing).
    #[test]
    fn the_solids_are_closed_and_face_outwards() {
        let c = [10, 20, 30];
        let near = |m: &Mesh3d, want: f64, what: &str| assert!((m.volume() - want).abs() < want * 0.03, "{what}: {} mm³, not {want}", m.volume());
        let tau = std::f64::consts::TAU;
        // the area of the 24-sided polygon in a circle of radius 1
        let area = 12.0 * (tau / 24.0).sin();
        for d in [[10.0, 0.0, 0.0], [0.0, 0.0, -10.0], [6.0, 0.0, 8.0], [-6.0, 8.0, 0.0]] {
            let mut m = Mesh3d::default();
            m.add_rod([1.0, 2.0, 3.0], add([1.0, 2.0, 3.0], d), 1.0, c, 24);
            near(&m, 10.0 * area, "rod");
            let mut m = Mesh3d::default();
            m.add_tube(&[[1.0, 2.0, 3.0], add([1.0, 2.0, 3.0], d)], 1.0, c, 24);
            near(&m, 10.0 * area, "straight wire");
        }
        let mut m = Mesh3d::default();
        m.add_tube(&[[0.0, 0.0, 0.0], [0.0, 0.0, 10.0], [10.0, 0.0, 10.0], [10.0, 10.0, 10.0], [10.0, 10.0, 0.0]], 1.0, c, 24);
        near(&m, 40.0 * area, "wire with three corners");
        let mut m = Mesh3d::default();
        m.add_turned([0.0; 3], [0.0, 1.0, 0.0], &[(0.0, 0.0), (0.0, 3.0), (6.0, 0.0)], 24, |_, _| c);
        near(&m, 9.0 * area * 2.0, "cone");
        let mut m = Mesh3d::default();
        m.add_block([5.0, 5.0, 1.0], [0.6, 0.8, 0.0], (2.0, 1.0), 3.0, c);
        near(&m, 24.0, "block");
    }

    #[test]
    fn a_rounded_path_keeps_its_ends_and_stays_inside_the_corner() {
        let p = rounded(&[[0.0; 3], [0.0, 0.0, 5.0], [5.0, 0.0, 5.0]], 1.0);
        assert_eq!((p[0], p[p.len() - 1]), ([0.0; 3], [5.0, 0.0, 5.0]));
        assert!(p.iter().all(|q| q[0] >= 0.0 && q[2] <= 5.0) && !p.contains(&[0.0, 0.0, 5.0]), "the corner itself is cut");
    }
}
