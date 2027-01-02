//! The room the parts of a hand-built board take over it, heights included (`Rooms`), so that the automatic layouts of the perfboard
//! and the stripboard do not put two parts where their bodies run into each other. The shapes are not known here: whoever asks for a
//! layout gives a measure of a part's body (`part_lib::hand_board::hand_rooms`, from the 3D view's shapes); without one the layouts
//! look only at the holes.

use crate::mount::Mount;
use crate::stripboard::{At, StripPart};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

/// Overlaps let pass (mm): between parts that stand stiff in the board (sockets, modules; headers end to end are drawn 0.4 mm into each
/// other and go in), and where one has leads that give (it leans out of the way).
pub const STIFF: f64 = 0.5;
pub const LEANS: f64 = 1.2;
/// How much less than that the layouts let pass: the ways out tried here are not quite those of the check (`body_clashes`).
const SPARE: (f64, f64) = (0.05, 0.2);

/// The holes' pitch (mm).
const PITCH: f64 = 2.54;

/// Whether a part with so many leads gives: two leads, or three in a row such as a TO-92.
pub fn leans(leads: usize, mount: &Mount) -> bool {
    leads <= 3 && !matches!(mount, Mount::Back { .. } | Mount::Adapter { .. } | Mount::Socket { .. })
}

/// The unit vectors a slice's outline is kept along: across, down and both diagonals (an octagon round it).
const AXES: [(f64, f64); 4] = {
    const D: f64 = std::f64::consts::FRAC_1_SQRT_2;
    [(1.0, 0.0), (0.0, 1.0), (D, D), (D, -D)]
};

/// A slice of a part's body: its heights and the octagon it fills, in mm from the part's first lead (x to the right, y down the rows).
#[derive(Clone, Debug, PartialEq)]
pub struct Slab {
    z: (f64, f64),
    reach: [(f64, f64); 4],
}

impl Slab {
    pub fn new(z: (f64, f64), points: impl Iterator<Item = (f64, f64)>) -> Slab {
        let mut reach = [(f64::INFINITY, f64::NEG_INFINITY); 4];
        for (x, y) in points {
            for (r, a) in reach.iter_mut().zip(AXES) {
                let t = x * a.0 + y * a.1;
                *r = (r.0.min(t), r.1.max(t));
            }
        }
        Slab { z, reach }
    }

    /// How far `other`, moved by `d` from this one's origin, has to go along `way` (a unit vector) to leave it: None when they are apart.
    fn way_out(&self, other: &Slab, d: (f64, f64), way: (f64, f64)) -> Option<f64> {
        if self.z.1.min(other.z.1) - self.z.0.max(other.z.0) < 0.05 {
            return None;
        }
        let mut out = f64::INFINITY;
        for ((a, b), n) in self.reach.iter().zip(&other.reach).zip(AXES) {
            let by = d.0 * n.0 + d.1 * n.1;
            let (past, before) = (a.1 - (b.0 + by), (b.1 + by) - a.0);
            if past <= 0.0 || before <= 0.0 {
                return None;
            }
            let along = way.0 * n.0 + way.1 * n.1;
            if along > 1e-6 {
                out = out.min(past / along);
            } else if along < -1e-6 {
                out = out.min(before / -along);
            }
        }
        Some(out)
    }
}

/// A part's body over its holes, and the circle round its first lead it stays in.
struct Room {
    slabs: Vec<Slab>,
    radius: f64,
}

/// The body of a part with its leads in these holes (`Rooms::new`).
type Measure = Box<dyn Fn(&StripPart) -> Vec<Slab> + Send + Sync>;

struct Inner {
    measure: Measure,
    /// What has been measured: by the part, for each way its leads lie (the holes from the first lead's).
    #[allow(clippy::type_complexity)]
    known: Mutex<HashMap<String, Vec<(Vec<(i32, i32)>, Arc<Room>)>>>,
}

/// The room each part takes over the board. The default knows nothing: every part is taken to be as big as its holes.
#[derive(Clone, Default)]
pub struct Rooms(Option<Arc<Inner>>);

fn from_first(leads: &[(String, At)]) -> impl Iterator<Item = (i32, i32)> + '_ {
    let f = leads.first().map_or((0, 0), |x| x.1);
    leads.iter().map(move |(_, a)| (i32::from(a.0) - i32::from(f.0), i32::from(a.1) - i32::from(f.1)))
}

impl Rooms {
    pub fn new(measure: impl Fn(&StripPart) -> Vec<Slab> + Send + Sync + 'static) -> Rooms {
        Rooms(Some(Arc::new(Inner { measure: Box::new(measure), known: Mutex::default() })))
    }

    /// Whether anything is known of the bodies (not the default).
    pub fn known(&self) -> bool {
        self.0.is_some()
    }

    fn room(i: &Inner, p: &StripPart) -> Arc<Room> {
        let mut known = i.known.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((_, r)) = known.get(&p.refdes).and_then(|v| v.iter().find(|(k, _)| k.len() == p.leads.len() && from_first(&p.leads).eq(k.iter().copied()))) {
            return r.clone();
        }
        let slabs = (i.measure)(p);
        let radius = slabs.iter().flat_map(|s| s.reach[..2].iter()).map(|r| r.0.abs().max(r.1.abs())).fold(0.0, f64::max) * std::f64::consts::SQRT_2;
        let r = Arc::new(Room { slabs, radius });
        known.entry(p.refdes.clone()).or_default().push((from_first(&p.leads).collect(), r.clone()));
        r
    }

    /// The pairs of parts that run into each other, by their places in `parts`.
    pub fn crowded(&self, parts: &[StripPart]) -> Vec<(usize, usize)> {
        if self.0.is_none() {
            return vec![];
        }
        (0..parts.len()).flat_map(|i| (i + 1..parts.len()).map(move |j| (i, j))).filter(|(i, j)| !self.fits(&parts[*i], std::iter::once(&parts[*j]))).collect()
    }

    /// Whether `p` can stand beside all of `others` (itself left out): no body in another's, but for what a part that leans gives.
    pub fn fits<'a>(&self, p: &StripPart, others: impl IntoIterator<Item = &'a StripPart>) -> bool {
        let Some(i) = &self.0 else { return true };
        let Some(at) = p.leads.first().map(|x| x.1) else { return true };
        let mine = Self::room(i, p);
        others.into_iter().filter(|q| q.refdes != p.refdes).all(|q| {
            let Some(to) = q.leads.first().map(|x| x.1) else { return true };
            let d = ((f64::from(to.1) - f64::from(at.1)) * PITCH, (f64::from(to.0) - f64::from(at.0)) * PITCH);
            let theirs = Self::room(i, q);
            if d.0.hypot(d.1) > mine.radius + theirs.radius {
                return true;
            }
            let slack = if leans(p.leads.len(), &p.mount) || leans(q.leads.len(), &q.mount) { LEANS - SPARE.1 } else { STIFF - SPARE.0 };
            // some way out within the slack
            (0..8).any(|k| {
                let (y, x) = (std::f64::consts::FRAC_PI_4 * f64::from(k)).sin_cos();
                let mut gone = 0.0;
                loop {
                    let now = (d.0 + x * gone, d.1 + y * gone);
                    let more = mine.slabs.iter().flat_map(|a| theirs.slabs.iter().filter_map(move |b| a.way_out(b, now, (x, y)))).fold(0.0, f64::max);
                    if more <= 0.0 {
                        return true;
                    }
                    gone += more + 1e-3;
                    if gone > slack {
                        return false;
                    }
                }
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::breadboard::Look;

    /// Every part a can 8 mm across and 10 mm high in the middle of its two leads; one named "T…" a table 20 mm wide, 8 mm up.
    fn rooms() -> Rooms {
        Rooms::new(|p| {
            let (a, b) = (p.leads[0].1, p.leads[1].1);
            let mid = ((f64::from(b.1) - f64::from(a.1)) * PITCH / 2.0, (f64::from(b.0) - f64::from(a.0)) * PITCH / 2.0);
            let (z, r) = if p.refdes.starts_with('T') { ((8.0, 10.0), 10.0) } else if p.refdes.starts_with('R') { ((0.0, 3.0), 4.0) } else { ((0.0, 10.0), 4.0) };
            vec![Slab::new(z, (0..32).map(|k| (f64::from(k) * std::f64::consts::TAU / 32.0).sin_cos()).map(|(y, x)| (mid.0 + r * x, mid.1 + r * y)))]
        })
    }

    fn part(refdes: &str, a: At, b: At) -> StripPart {
        StripPart { refdes: refdes.into(), look: Look::TwoLead, leads: vec![("1".into(), a), ("2".into(), b)], mount: Mount::Leaded }
    }

    #[test]
    fn bodies_are_kept_apart_round_and_by_height() {
        let (r, c) = (rooms(), part("C1", (10, 10), (10, 12)));
        let fits = |p: &StripPart| r.fits(p, [&c]);
        // 7.6 mm on: 0.4 mm into it, which leads give; 5.1 mm on they do not
        assert!(fits(&part("C2", (13, 10), (13, 12))) && !fits(&part("C2", (12, 10), (12, 12))));
        // turned, the body goes with its leads
        assert!(!fits(&part("C2", (10, 13), (12, 13))) && fits(&part("C2", (11, 13), (13, 13))), "two holes across: into it a row down, clear two rows down (corner to corner)");
        // a low part under a table, not a tall one
        let t = part("T1", (10, 10), (10, 12));
        assert!(r.fits(&part("R1", (11, 10), (11, 12)), [&t]) && !r.fits(&part("C2", (11, 10), (11, 12)), [&t]));
        assert!(Rooms::default().fits(&c, [&part("C2", (10, 10), (10, 12))]), "nothing known: the holes alone count");
        assert_eq!(r.crowded(&[c.clone(), part("C2", (12, 10), (12, 12)), part("C3", (20, 10), (20, 12))]), [(0, 1)]);
    }
}
