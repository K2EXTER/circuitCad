//! A transistor's safe operating area (SOA) from its data sheet: for each pulse width the current it stands at each voltage, on
//! logarithmic axes. At a high voltage it stands less than its heat alone allows: the current crowds into a part of the die (a MOSFET
//! held half on below its zero-temperature-coefficient point, a bipolar transistor's second breakdown).

use serde::{Deserialize, Serialize};

/// One line of the graph: the corner where it leaves the pulse current's ceiling or the on-resistance's line, any bends, and its end at
/// the rated voltage.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SoaCurve {
    /// The single pulse's length (s); 0: for good ("DC").
    pub t: f64,
    /// `[V, A]`, by voltage.
    pub points: Vec<[f64; 2]>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SoaRating {
    /// By pulse length, the shortest first, "DC" last.
    pub curves: Vec<SoaCurve>,
    /// The junction temperature the graph is drawn to (°C), from 25 °C.
    pub tj: f64,
    /// The figure it was read from.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub from: String,
}

impl SoaCurve {
    /// The current allowed at `v` volts: straight between the points on logarithmic axes, on along the last line past them. Left of the
    /// corner the same power (no transistor gets past its on-resistance there, and one that is fully on is no matter of this graph).
    fn amps_at(&self, v: f64) -> f64 {
        let p = &self.points;
        let Some(first) = p.first() else { return 0.0 };
        if v <= first[0] || p.len() < 2 {
            return first[1] * first[0] / v.max(1e-9);
        }
        let k = p[1..p.len() - 1].iter().position(|q| v <= q[0]).unwrap_or(p.len() - 2);
        let (a, b) = (p[k], p[k + 1]);
        let f = (v / a[0]).ln() / (b[0] / a[0]).ln();
        a[1] * (b[1] / a[1]).powf(f)
    }
}

/// Longer than this counts as for good when the graph has no "DC" line (its heat is the thermal check's).
const LONG: f64 = 1.0;

impl SoaRating {
    /// The current line `c` allows at `v` volts, at most the graph's ceiling (the largest pulse current).
    pub fn amps(&self, c: &SoaCurve, v: f64) -> f64 {
        let ceiling = self.curves.iter().filter_map(|c| c.points.first()).map(|p| p[1]).fold(0.0, f64::max);
        c.amps_at(v).min(ceiling)
    }

    /// The rating with a "DC" line when the graph has none: the longest pulse's line lowered to the rated power `p_max` (W) at its corner,
    /// so that it bends where that one does. Whether one was added.
    pub fn with_dc(&self, p_max: Option<f64>) -> (SoaRating, bool) {
        let mut out = self.clone();
        let long = self.curves.last().filter(|c| c.t > 0.0).and_then(|c| c.points.first().map(|p| (c, p[0] * p[1])));
        let (Some((long, corner)), Some(p)) = (long, p_max.filter(|p| *p > 0.0)) else { return (out, false) };
        let share = (p / corner).min(1.0);
        out.curves.push(SoaCurve { t: 0.0, points: long.points.iter().map(|q| [q[0], q[1] * share]).collect() });
        (out, true)
    }

    /// How much of the graph's current is left when the pulse starts from a junction at `temp_c`.
    pub fn derate(&self, temp_c: f64) -> f64 {
        ((self.tj - temp_c) / (self.tj - 25.0)).clamp(0.0, 1.0)
    }

    /// How long the part stands `v` volts and `i` amperes at once (s), its currents scaled by `k` (`derate`); infinite: for good. Between
    /// two lines on logarithmic axes; above the shortest pulse's line, and between the longest pulse's and "DC", the time falls with the
    /// square of the current (the die warms with the root of the time).
    pub fn allowed(&self, v: f64, i: f64, k: f64) -> f64 {
        let pulses: Vec<&SoaCurve> = self.curves.iter().filter(|c| c.t > 0.0 && !c.points.is_empty()).collect();
        let dc = self.curves.iter().find(|c| c.t == 0.0 && !c.points.is_empty()).map_or(0.0, |c| k * self.amps(c, v));
        let (Some(short), Some(long)) = (pulses.first(), pulses.last()) else { return if i <= dc { f64::INFINITY } else { 0.0 } };
        if i <= dc || i <= 0.0 {
            return f64::INFINITY;
        }
        let top = k * self.amps(short, v);
        if i >= top {
            return short.t * (top / i).powi(2);
        }
        let low = k * self.amps(long, v);
        if i <= low {
            let t = long.t * ((low - dc) / (i - dc)).powi(2);
            return if dc == 0.0 && t > LONG { f64::INFINITY } else { t };
        }
        for w in pulses.windows(2) {
            let (a, b) = (k * self.amps(w[0], v), k * self.amps(w[1], v));
            if i > b && a > b {
                let f = (a / i).ln() / (a / b).ln();
                return w[0].t * (w[1].t / w[0].t).powf(f.clamp(0.0, 1.0));
            }
        }
        long.t
    }

    /// What is wrong with the readings, for the part form and the tests.
    pub fn problem(&self) -> Option<String> {
        if self.curves.is_empty() || self.tj <= 25.0 {
            return Some("SOA の線と、図の接合部の温度 (25 °C より上) が要ります".into());
        }
        for c in &self.curves {
            let name = if c.t == 0.0 { "DC".to_string() } else { format!("{} s", c.t) };
            if c.points.len() < 2 || c.points.iter().flatten().any(|x| !(x.is_finite() && *x > 0.0)) {
                return Some(format!("SOA の {name} の線には、0 より大きい (電圧, 電流) の点が 2 つ以上要ります"));
            }
            if c.points.windows(2).any(|w| w[1][0] <= w[0][0] || w[1][1] > w[0][1]) {
                return Some(format!("SOA の {name} の線は、電圧の小さい順に、電流が増えないように入れてください"));
            }
        }
        let key = |c: &SoaCurve| if c.t == 0.0 { f64::INFINITY } else { c.t };
        for w in self.curves.windows(2) {
            if key(&w[1]) <= key(&w[0]) {
                return Some("SOA の線は、パルスの短い順に、DC を最後に並べてください".into());
            }
            // a longer pulse never stands more
            if w[1].points.iter().any(|p| p[1] > 1.02 * self.amps(&w[0], p[0])) {
                return Some(format!("SOA の {} s の線が、短いパルスの線より上にあります", w[1].t));
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn soa(dc: bool) -> SoaRating {
        let line = |t: f64, v: f64, i: f64| SoaCurve { t, points: vec![[v, i], [100.0, i * v / 100.0]] };
        let mut curves = vec![line(1e-4, 10.0, 100.0), line(1e-3, 3.0, 100.0), line(1e-2, 2.0, 50.0)];
        if dc {
            curves.push(line(0.0, 1.0, 30.0));
        }
        SoaRating { curves, tj: 175.0, from: String::new() }
    }

    #[test]
    fn the_time_allowed_follows_the_lines() {
        let s = soa(true);
        assert_eq!(s.problem(), None);
        // constant power lines: 1000 W for 0.1 ms, 300 W for 1 ms, 100 W for 10 ms, 30 W for good
        assert!((s.curves[0].amps_at(50.0) - 20.0).abs() < 1e-9 && s.amps(&s.curves[0], 5.0) == 100.0);
        let t = |p: f64| s.allowed(50.0, p / 50.0, 1.0);
        assert!((t(1000.0) / 1e-4 - 1.0).abs() < 1e-9 && (t(300.0) / 1e-3 - 1.0).abs() < 1e-6 && (t(100.0) / 1e-2 - 1.0).abs() < 1e-6);
        assert!(t(500.0) > 1e-4 && t(500.0) < 1e-3);
        assert!((t(2000.0) / 0.25e-4 - 1.0).abs() < 1e-9);
        assert!(t(29.0).is_infinite() && t(31.0) > 0.1);
        // hot at the start: half of the current at 100 °C
        assert!((s.derate(100.0) - 0.5).abs() < 1e-12 && (s.allowed(50.0, 10.0, 0.5) / 1e-4 - 1.0).abs() < 1e-9);
        // fully on: 60 A at 0.5 V is 30 W, for good
        assert!(s.allowed(0.5, 59.0, 1.0).is_infinite());
        // a DC line from the rated power, where the graph has none
        let (d, added) = soa(false).with_dc(Some(30.0));
        assert!(added && (d.amps(&d.curves[3], 50.0) - 0.6).abs() < 1e-9 && !s.with_dc(Some(30.0)).1);
        // without a DC line, what would take longer than a second is left to the heat
        assert!(soa(false).allowed(50.0, 0.1, 1.0).is_infinite() && (soa(false).allowed(50.0, 1.0, 1.0) / 4e-2 - 1.0).abs() < 1e-6);
    }

    #[test]
    fn readings_out_of_order_are_said() {
        let mut s = soa(true);
        s.curves.swap(0, 1);
        assert!(s.problem().unwrap().contains("短い順"));
        let mut s = soa(true);
        s.curves[1].points[0][1] = 500.0;
        assert!(s.problem().is_some());
        assert!(SoaRating::default().problem().is_some());
    }
}
