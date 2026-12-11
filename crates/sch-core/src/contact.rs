//! How a switch's contact moves during a transient run: when it closes and opens again, and how it bounces (chatters) each time,
//! as a real mechanical contact does for a millisecond or so. A push button (`SW_PUSH`) closes, a slide switch (`SW_SLIDE`) goes to
//! B; a relay's contact can be drawn as one of them. The simulator turns this into the `PWL` of the source inside the part's model
//! that holds its position (`sim_core::live_logic::switch_of`), so every analysis but the transient one still sees it at rest.

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ContactMotion {
    /// When the contact closes (a push button is pressed, a slide switch goes to B), in seconds.
    pub at: f64,
    /// When it opens again (released, back to A), in seconds; 0 = it stays.
    #[serde(default)]
    pub release: f64,
    /// How many times it bounces open again after it first closes (and closed again after it first opens).
    #[serde(default)]
    pub bounces: u32,
    /// How long the bouncing lasts after each move, in seconds.
    #[serde(default)]
    pub span: f64,
}

impl Default for ContactMotion {
    fn default() -> Self {
        Self { at: 1e-3, release: 6e-3, bounces: 4, span: 1e-3 }
    }
}

/// How long the contact takes to go from one position to the other (the ramp of the position source).
pub const EDGE: f64 = 1e-7;

impl ContactMotion {
    /// The position over time as `(seconds, 0 or 1)` corners of a piecewise-linear source: 0 at rest, 1 moved (closed / at B).
    /// Each move is followed by `bounces` short returns to where it came from, each shorter than the one before (a real contact
    /// bounces less and less), all within `span`.
    pub fn steps(&self) -> Vec<(f64, f64)> {
        let mut out = vec![(0.0, 0.0)];
        let at = self.at.max(0.0);
        let mut level = 0.0;
        let mut go = |t: f64, to: f64, out: &mut Vec<(f64, f64)>| {
            let t = t.max(out.last().map_or(0.0, |p| p.0 + EDGE));
            out.push((t, level));
            out.push((t + EDGE, to));
            level = to;
        };
        let mut moves = vec![(at, 1.0)];
        if self.release > at {
            moves.push((self.release, 0.0));
        }
        for (i, (t0, to)) in moves.iter().copied().enumerate() {
            // the bouncing must be over before the next move
            let room = moves.get(i + 1).map_or(f64::INFINITY, |m| m.0 - t0);
            let span = self.span.max(0.0).min(0.8 * room);
            go(t0, to, &mut out);
            let n = if span > 4.0 * EDGE { self.bounces } else { 0 };
            // bounce k lasts in proportion to (n − k): the first is the longest
            let total: f64 = (1..=n).map(|k| f64::from(n + 1 - k)).sum();
            let mut t = t0;
            for k in 1..=n {
                let len = span * f64::from(n + 1 - k) / total;
                // away for 40 % of the bounce, back for the rest
                go(t + 0.3 * len, 1.0 - to, &mut out);
                go(t + 0.7 * len, to, &mut out);
                t += len;
            }
        }
        out
    }

    /// A short line for the screens: "1 ms で閉じ、6 ms で開く (それぞれ 4 回ばたつく、1 ms)".
    pub fn summary(&self, f: impl Fn(f64) -> String) -> String {
        let mut s = format!("{}s で閉じ", f(self.at));
        if self.release > self.at {
            s += &format!("、{}s で開く", f(self.release));
        }
        if self.bounces > 0 && self.span > 0.0 {
            s += &format!(" (そのたびに {} 回ばたつく、{}s)", self.bounces, f(self.span));
        }
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The times the position crosses one half, and which way.
    fn crossings(s: &[(f64, f64)]) -> Vec<(f64, bool)> {
        s.windows(2).filter(|w| (w[0].1 - 0.5) * (w[1].1 - 0.5) < 0.0).map(|w| (w[0].0, w[1].1 > 0.5)).collect()
    }

    #[test]
    fn a_contact_closes_bounces_and_opens() {
        let m = ContactMotion { at: 1e-3, release: 6e-3, bounces: 3, span: 1e-3 };
        let s = m.steps();
        // the corners go forward in time
        assert!(s.windows(2).all(|w| w[1].0 > w[0].0), "{s:?}");
        let c = crossings(&s);
        // close + 3 × (open, close), then open + 3 × (close, open)
        assert_eq!(c.len(), 2 * (1 + 2 * 3));
        assert!(c[0].1 && (c[0].0 - 1e-3).abs() < 1e-9);
        assert!(c.iter().filter(|x| x.0 < 5e-3).all(|x| x.0 < 2e-3), "the bouncing is over within the span");
        assert!(!c.last().unwrap().1, "it ends open");
        assert_eq!(s.last().unwrap().1, 0.0);
        // the bounces get shorter
        let away: Vec<f64> = c[1..7].chunks(2).map(|p| p[1].0 - p[0].0).collect();
        assert!(away.windows(2).all(|w| w[1] < w[0]), "{away:?}");
    }

    #[test]
    fn a_contact_that_stays_closed() {
        let m = ContactMotion { at: 2e-3, release: 0.0, bounces: 0, span: 0.0 };
        let c = crossings(&m.steps());
        assert_eq!(c.len(), 1);
        assert_eq!(m.steps().last().unwrap().1, 1.0);
        // too short a span for the next move: the bounces fit before it
        let m = ContactMotion { at: 1e-3, release: 1.5e-3, bounces: 5, span: 10e-3 };
        let c = crossings(&m.steps());
        assert!(c.iter().filter(|x| x.0 < 1.5e-3).count() == 11, "{c:?}");
    }
}
