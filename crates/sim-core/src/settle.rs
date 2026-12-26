//! A switching supply measured once it has settled (V3, AA2): the transient run goes on until the means over whole periods stop
//! moving, then the last periods are kept and read: the output and its ripple, the efficiency, what each part turns to heat. A sweep
//! of the load goes on from the settled state of the point before, so the start-up is solved once per input voltage.
//!
//! Skipping the start-up (extrapolation, shooting) was tried on 2026-12-26 and dropped: the IC models' current limits and latches are
//! too far from linear for it to be faster (`docs/code-notes/sim-core/analyses.md`). This only stops at the right moment.
//!
//! Settled means: over four blocks of whole periods, together the last sixth of the run or more, the voltage of every output net and the
//! current of every source moved by less than `tol`, and what a steady drift still has ahead of it (the steps shrink by a ratio: the
//! rest of a geometric series) is less than `tol` too.

use crate::circuit::{Circuit, Element};
use crate::dc::SimError;
use crate::netcurrent::terminals_of;
use crate::tran::{TranResult, TranRun, TranSettings, TranWatch};
use crate::waveform::Waveform;
use std::sync::Arc;

#[derive(Clone, Debug)]
pub struct SettleSettings {
    /// The largest time step (s).
    pub tstep: f64,
    pub uic: bool,
    /// How far (as a share) the means may still move.
    pub tol: f64,
    /// Give up after this much simulated time (s): per point in a sweep.
    pub limit: f64,
    /// The parts that are the load; empty: the resistors and current sources from an output to ground that take the most.
    pub loads: Vec<String>,
}

impl Default for SettleSettings {
    fn default() -> Self {
        Self { tstep: 100e-9, uic: true, tol: 1e-3, limit: 50e-3, loads: vec![] }
    }
}

/// Periods in a block, and in the measurement, at least; irregular switching needs more for a mean that stands still.
const BLOCK: f64 = 12.0;
const BLOCK_IRREGULAR: f64 = 60.0;
/// The measurement goes on until the coils and capacitors take in, or give back, less than this share of the input power over it (a
/// comparator that skips pulses stores a little more in one period and less in the next), at most `LONGEST` times as long.
const STORED: f64 = 2e-3;
const LONGEST: usize = 16;

/// One load: the part and what it gets.
#[derive(Clone, Debug, PartialEq)]
pub struct LoadReading {
    pub part: String,
    pub net: String,
    pub volts: f64,
    pub amps: f64,
    pub watts: f64,
    /// Peak to peak of the voltage (V).
    pub ripple: f64,
}

/// The settled circuit, read over whole periods.
#[derive(Clone, Debug, Default)]
pub struct SettleReading {
    /// Whether the means stood still before the time was up.
    pub settled: bool,
    /// From when on they did, and the end of the run (s of simulated time, from the start of this point).
    pub settled_at: f64,
    pub solved: f64,
    /// The largest movement (share) at the end, and what moved.
    pub drift: f64,
    pub drift_of: String,
    /// The switching frequency (Hz); 0 without switching or with `regular` false: the periods differ (light load, a gated oscillator).
    pub freq: f64,
    pub regular: bool,
    /// Per source that delivers: (part, W).
    pub inputs: Vec<(String, f64)>,
    pub p_in: f64,
    pub loads: Vec<LoadReading>,
    pub p_out: f64,
    pub efficiency: Option<f64>,
    /// What every other part turns to heat (W), largest first.
    pub losses: Vec<(String, f64)>,
    /// `p_in - p_out` less the losses listed: the base currents of transistors.
    pub rest: f64,
}

/// Mean of `v` over `[t0, t1]`, and its lowest and highest value there.
fn mean_range(t: &[f64], v: &[f64], t0: f64, t1: f64) -> (f64, f64, f64) {
    let (mut sum, mut lo, mut hi) = (0.0, f64::MAX, f64::MIN);
    let first = t.partition_point(|x| *x <= t0).max(1);
    for k in first..t.len() {
        let (a, b) = (t[k - 1].max(t0), t[k].min(t1));
        if b <= a {
            if t[k - 1] >= t1 {
                break;
            }
            continue;
        }
        let at = |x: f64| v[k - 1] + (v[k] - v[k - 1]) * (x - t[k - 1]) / (t[k] - t[k - 1]);
        let (va, vb) = (at(a), at(b));
        sum += 0.5 * (va + vb) * (b - a);
        (lo, hi) = (lo.min(va).min(vb), hi.max(va).max(vb));
    }
    if hi < lo {
        let x = v.last().copied().unwrap_or(0.0);
        return (x, x, x);
    }
    (sum / (t1 - t0), lo, hi)
}

/// How the circuit repeats in a stretch of the run.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Beat {
    /// This period, again and again.
    Regular(f64),
    /// It switches, but not evenly: the mean time between edges.
    Irregular(f64),
}

/// The beat of the signal `v`: rising edges (30 % / 70 %) for the rough time, then the lag at which the signal repeats itself best (the
/// YIN measure: a coil that rings between two pulses has edges of its own, but repeats only with the whole period).
fn beat_of(t: &[f64], v: &[f64]) -> Option<Beat> {
    let (lo, hi) = v.iter().fold((f64::MAX, f64::MIN), |(l, h), x| (l.min(*x), h.max(*x)));
    let (up, down) = (lo + 0.7 * (hi - lo), lo + 0.3 * (hi - lo));
    let (mut high, mut edges) = (true, vec![]);
    for i in 0..v.len() {
        if !high && v[i] > up {
            edges.push(t[i]);
            high = true;
        } else if high && v[i] < down {
            high = false;
        }
    }
    if edges.len() < 6 {
        return None;
    }
    let rough = (edges[edges.len() - 1] - edges[0]) / (edges.len() - 1) as f64;
    let end = t[t.len() - 1];
    const N: usize = 4096;
    let span = (24.0 * rough).min(end - t[0]);
    let dt = span / (N - 1) as f64;
    let (mut x, mut k) = (Vec::with_capacity(N), 1);
    for i in 0..N {
        let at = end - span + i as f64 * dt;
        while k + 1 < t.len() && t[k] < at {
            k += 1;
        }
        let w = t[k] - t[k - 1];
        x.push(if w > 0.0 { v[k - 1] + (v[k] - v[k - 1]) * ((at - t[k - 1]) / w).clamp(0.0, 1.0) } else { v[k] });
    }
    let half = N / 2;
    let d: Vec<f64> = (0..half).map(|lag| (0..half).map(|i| (x[i] - x[i + lag]).powi(2)).sum()).collect();
    let mut sum = 0.0;
    let rel: Vec<f64> = (0..half)
        .map(|lag| {
            sum += d[lag];
            if lag == 0 || sum <= 0.0 { 1.0 } else { d[lag] * lag as f64 / sum }
        })
        .collect();
    let mut lag = (2..half - 1).find(|&l| rel[l] < 0.12);
    if let Some(l) = &mut lag {
        while *l + 1 < half - 1 && rel[*l + 1] < rel[*l] {
            *l += 1;
        }
    }
    let Some(l) = lag else { return Some(Beat::Irregular(rough)) };
    // as many periods as fit give the length to a small part of a sample
    let fine = |l: usize| {
        let (a, b, c) = (d[l - 1], d[l], d[l + 1]);
        let bend = a - 2.0 * b + c;
        l as f64 + if bend > 0.0 { (0.5 * (a - c) / bend).clamp(-0.5, 0.5) } else { 0.0 }
    };
    let mut p = fine(l);
    let mut n = 1.0;
    while (n + 1.0) * p + 2.0 < half as f64 {
        n += 1.0;
        let near = (n * p).round() as usize;
        let reach = (0.1 * p).ceil() as usize;
        let from = near.saturating_sub(reach).max(1);
        let best = (from..=(near + reach).min(half - 2)).min_by(|a, b| d[*a].total_cmp(&d[*b])).unwrap_or(near);
        p = fine(best) / n;
    }
    Some(Beat::Regular(p * dt))
}

/// The slowest period a source of the circuit keeps itself (a PWM drive, the mains): everything repeats with it.
fn source_period(c: &Circuit) -> Option<f64> {
    fn of(w: &Waveform) -> Option<f64> {
        match w {
            Waveform::Pulse { per, .. } if per.is_finite() && *per > 0.0 => Some(*per),
            Waveform::Sin { va, freq, .. } if *freq > 0.0 && *va != 0.0 => Some(1.0 / freq),
            Waveform::Sum(l) => l.iter().filter_map(of).fold(None, |a, b| Some(a.map_or(b, |a: f64| a.max(b)))),
            Waveform::Dip { wave, .. } => of(wave),
            _ => None,
        }
    }
    c.elements.iter().filter_map(|e| if let Element::VSource { wave, .. } | Element::ISource { wave, .. } = e { of(wave) } else { None }).fold(None, |a, b| Some(a.map_or(b, |a: f64| a.max(b))))
}

fn part_of(name: &str) -> &str {
    name.split('.').next().unwrap_or(name)
}

/// The two ends of what can be a load.
fn ends(e: &Element) -> Option<(usize, usize)> {
    match e {
        Element::Resistor { a, b, .. } => Some((*a, *b)),
        Element::ISource { from, to, .. } => Some((*from, *to)),
        Element::VSource { p, n, .. } => Some((*p, *n)),
        _ => None,
    }
}

/// The parts that may be the load: resistors and current sources of the schematic between ground and a net that no source holds.
pub fn load_candidates(c: &Circuit) -> Vec<String> {
    let held: Vec<usize> = c.elements.iter().filter_map(|e| if let Element::VSource { name, p, n, .. } = e { (!name.contains('.')).then_some([*p, *n]) } else { None }).flatten().collect();
    c.elements
        .iter()
        .filter(|e| matches!(e, Element::Resistor { .. } | Element::ISource { .. }) && !e.name().contains('.'))
        .filter(|e| ends(e).is_some_and(|(a, b)| (a == 0) != (b == 0) && !held.contains(&(a + b))))
        .map(|e| e.name().to_string())
        .collect()
}

/// A run followed until it settles.
struct Follower<'a> {
    c: &'a Circuit,
    s: &'a SettleSettings,
    run: TranRun,
    /// (name, signal, whether it is a current) of what must stand still.
    watched: Vec<(String, String, bool)>,
    /// The coils' two nodes; without a coil, every net against ground.
    clocks: Vec<(usize, usize)>,
    fixed: Option<f64>,
    beat: Option<Beat>,
    supply: f64,
    block: f64,
    /// The last point of the stretch before: the next one starts with it.
    tail: Option<(f64, Vec<f64>)>,
    /// The sources with an ideal capacitor straight across them, with their node (see `mend`).
    bridged: Vec<(String, usize)>,
}

/// The fewest periods in a block: one of the mains, a dozen of a converter's.
fn least(p: f64) -> f64 {
    if p > 1e-3 { 1.0 } else { BLOCK }
}

impl<'a> Follower<'a> {
    fn new(c: &'a Circuit, s: &'a SettleSettings, watch: Option<Arc<TranWatch>>) -> Result<Self, SimError> {
        for l in &s.loads {
            if !c.elements.iter().any(|e| part_of(e.name()).eq_ignore_ascii_case(l)) {
                return Err(SimError::Invalid(format!("負荷の {l} が、回路にありません")));
            }
        }
        let mut run = TranRun::start(c, &TranSettings { tstop: s.limit.min(s.tstep * 5e5), tstep: s.tstep, uic: s.uic }, None)?;
        if let Some(w) = watch {
            run.watch(w);
        }
        let mut watched: Vec<(String, String, bool)> = vec![];
        let loads = if s.loads.is_empty() { load_candidates(c) } else { s.loads.clone() };
        for e in c.elements.iter().filter(|e| loads.iter().any(|l| part_of(e.name()).eq_ignore_ascii_case(l))) {
            let mut nodes = vec![];
            terminals_of(e, 1.0, |n, _| nodes.push(n));
            for n in nodes.into_iter().filter(|n| *n != 0 && !c.names[*n].contains('.')) {
                let sig = format!("V({})", c.names[n]);
                if !watched.iter().any(|w| w.1 == sig) {
                    watched.push((c.names[n].clone(), sig, false));
                }
            }
        }
        for e in c.elements.iter().filter(|e| matches!(e, Element::VSource { .. }) && !e.name().contains('.')) {
            watched.push((e.name().to_string(), format!("I({})", e.name()), true));
        }
        let coils: Vec<(usize, usize)> = c.elements.iter().filter_map(|e| if let Element::Inductor { name, a, b, .. } = e { (!crate::is_board_wiring(name)).then_some((*a, *b)) } else { None }).collect();
        let clocks = if coils.is_empty() { (1..c.names.len()).filter(|k| !c.names[*k].contains('.')).map(|k| (k, 0)).collect() } else { coils };
        let supply = c.elements.iter().filter_map(|e| if let Element::VSource { wave, name, .. } = e { (!name.contains('.')).then(|| wave.dc_value().abs()) } else { None }).fold(0.0, f64::max);
        let fixed = source_period(c);
        let block = fixed.map_or(200.0 * s.tstep, |p| 3.0 * p);
        let held: Vec<(String, usize)> = c
            .elements
            .iter()
            .filter_map(|e| match e {
                Element::VSource { name, p, n: 0, .. } if *p != 0 => Some((name.clone(), *p)),
                _ => None,
            })
            .collect();
        let bridged = held
            .iter()
            .filter(|(_, p)| held.iter().filter(|h| h.1 == *p).count() == 1)
            .filter(|(_, p)| c.elements.iter().any(|e| matches!(e, Element::Capacitor { a, b, .. } if (*a, *b) == (*p, 0) || (*a, *b) == (0, *p))))
            .cloned()
            .collect();
        let mut f = Self { c, s, run, watched, clocks, fixed, beat: fixed.map(Beat::Regular), supply, block, tail: None, bridged };
        let start = f.run.drain();
        f.keep_tail(&start);
        Ok(f)
    }

    /// The voltage between two nodes over a stretch.
    fn between(&self, w: &TranResult, (a, b): (usize, usize)) -> Vec<f64> {
        let of = |n: usize| if n == 0 { None } else { w.signal(&format!("V({})", self.c.names[n])).map(|s| s.values.as_slice()) };
        match (of(a), of(b)) {
            (Some(a), Some(b)) => a.iter().zip(b).map(|(a, b)| a - b).collect(),
            (Some(a), None) => a.to_vec(),
            (None, Some(b)) => b.iter().map(|b| -b).collect(),
            (None, None) => vec![0.0; w.time.len()],
        }
    }

    fn find_beat(&self, w: &TranResult) -> Option<Beat> {
        let swing = |v: &[f64]| v.iter().copied().fold(f64::MIN, f64::max) - v.iter().copied().fold(f64::MAX, f64::min);
        let best = self.clocks.iter().map(|k| self.between(w, *k)).max_by(|a, b| swing(a).total_cmp(&swing(b)))?;
        // a coil that has not begun to switch, or an amplifier at rest
        if swing(&best) < 0.05 * self.supply.max(1e-3) {
            return None;
        }
        beat_of(&w.time, &best)
    }

    fn advance(&mut self, span: f64) -> Result<TranResult, SimError> {
        let end = self.run.time() + span;
        self.run.extend(end + span);
        self.run.advance_to(end)?;
        let mut w = self.run.drain();
        self.mend(&mut w);
        let tail = self.tail.take();
        self.keep_tail(&w);
        if let Some((t, x)) = tail {
            w.time.insert(0, t);
            w.signals.iter_mut().zip(x).for_each(|(s, x)| s.values.insert(0, x));
        }
        Ok(w)
    }

    fn keep_tail(&mut self, w: &TranResult) {
        if let Some(t) = w.time.last() {
            self.tail = Some((*t, w.signals.iter().map(|s| s.values.last().copied().unwrap_or(0.0)).collect()));
        }
    }

    /// The current of an ideal capacitor straight across an ideal source is C·dv/dt of a voltage that cannot move: nothing. The
    /// trapezoid rule leaves the current of the first instant alternating there for good, hundreds of amperes that also show in the
    /// source. The capacitor gets its zero, the source what the rest of the circuit takes.
    fn mend(&self, w: &mut TranResult) {
        for (source, node) in &self.bridged {
            let mut sum = vec![0.0; w.time.len()];
            for e in self.c.elements.iter().filter(|e| e.name() != source) {
                let Some(k) = w.signals.iter().position(|s| s.name.strip_prefix("I(").and_then(|x| x.strip_suffix(')')) == Some(e.name())) else { continue };
                if let Element::Capacitor { a, b, .. } = e
                    && a + b == *node
                    && a * b == 0
                {
                    w.signals[k].values.fill(0.0);
                    continue;
                }
                terminals_of(e, 1.0, |n, sign| {
                    if n == *node {
                        sum.iter_mut().zip(&w.signals[k].values).for_each(|(s, x)| *s += sign * x);
                    }
                });
            }
            if let Some(s) = w.signals.iter_mut().find(|s| s.name == format!("I({source})")) {
                s.values = sum;
            }
        }
    }

    /// Solves on until the means stand still, then the periods to measure.
    fn settle(&mut self) -> Result<(SettleReading, TranResult), SimError> {
        let t0 = self.run.time();
        let mut means: Vec<(f64, Vec<f64>)> = vec![];
        let mut r = SettleReading { drift: f64::INFINITY, ..Default::default() };
        // without a coil there may be nothing that switches: a linear supply settles too
        let coils = self.c.elements.iter().any(|e| matches!(e, Element::Inductor { .. }));
        loop {
            let gone = self.run.time() - t0;
            if gone >= self.s.limit * (1.0 - 1e-9) {
                break;
            }
            let w = self.advance(self.block.min(self.s.limit - gone))?;
            if self.fixed.is_none() {
                self.beat = self.find_beat(&w);
            }
            let (from, to) = (w.time[0], w.time[w.time.len() - 1]);
            let gone = to - t0;
            let whole = match self.beat {
                Some(Beat::Regular(p)) => ((to - from) / p * (1.0 + 1e-9)).floor() * p,
                Some(Beat::Irregular(_)) => to - from,
                None if coils => 0.0,
                None => to - from,
            };
            self.block = match self.beat {
                Some(Beat::Regular(p)) => (least(p) * p).max((0.05 * gone / p).ceil() * p),
                Some(Beat::Irregular(p)) => (BLOCK_IRREGULAR * p).max(0.05 * gone),
                None => (1.5 * self.block).min(self.s.limit / 4.0).max(0.05 * gone),
            };
            if whole <= 0.0 {
                means.clear();
                continue;
            }
            let m: Vec<f64> = self.watched.iter().map(|(_, sig, _)| w.signal(sig).map_or(0.0, |s| mean_range(&w.time, &s.values, to - whole, to).0)).collect();
            means.push((from - t0, m));
            if means.len() < 4 {
                continue;
            }
            let last = &means[means.len() - 4..];
            let top = |current: bool| self.watched.iter().zip(&last[3].1).filter(|(w, _)| w.2 == current).map(|(_, v)| v.abs()).fold(0.0, f64::max);
            let (volts, amps) = (top(false).max(1e-3), top(true).max(1e-6));
            (r.drift, r.drift_of) = (0.0, String::new());
            for (k, (name, _, current)) in self.watched.iter().enumerate() {
                let size = if *current { amps } else { volts };
                let y: Vec<f64> = last.iter().map(|(_, m)| m[k] / size).collect();
                let spread = y.iter().copied().fold(f64::MIN, f64::max) - y.iter().copied().fold(f64::MAX, f64::min);
                let d = [y[1] - y[0], y[2] - y[1], y[3] - y[2]];
                let ahead = if d.iter().all(|x| *x > 0.0) || d.iter().all(|x| *x < 0.0) {
                    let ratio = (d[2] / d[0]).sqrt().min(0.95);
                    d[2].abs() * ratio / (1.0 - ratio)
                } else {
                    0.0
                };
                // the supply's current is read from narrow pulses: its mean is rougher than a voltage's
                let moved = spread.max(ahead) / if *current { 3.0 } else { 1.0 };
                if moved > r.drift {
                    (r.drift, r.drift_of) = (moved, name.clone());
                }
            }
            let tol = self.s.tol * if matches!(self.beat, Some(Beat::Irregular(_))) { 5.0 } else { 1.0 };
            if r.drift <= tol {
                r.settled = true;
                r.settled_at = last[0].0;
                break;
            }
        }
        let span = match self.beat {
            Some(Beat::Regular(p)) => least(p) * p,
            Some(Beat::Irregular(p)) => BLOCK_IRREGULAR * p,
            None if coils => return Err(SimError::Invalid(format!("{} まで解きましたが、スイッチングが始まりません。EN・UVLO のピンと入力の電圧を確かめてください", crate::format_time(self.s.limit)))),
            None => self.block,
        };
        let mut w = self.advance(span)?;
        let mut stored = self.read(&w, &mut r);
        let mut pieces = 1;
        while r.settled && pieces < LONGEST && stored.abs() > STORED * r.p_in {
            for _ in 0..pieces {
                let more = self.advance(span)?;
                w.time.extend(&more.time[1..]);
                w.signals.iter_mut().zip(&more.signals).for_each(|(a, b)| a.values.extend(&b.values[1..]));
            }
            pieces *= 2;
            let before = std::mem::replace(&mut stored, self.read(&w, &mut r));
            // what the samples lose at the switching corners does not go away with a longer look
            if stored.abs() > 0.7 * before.abs() {
                break;
            }
        }
        r.solved = self.run.time() - t0;
        (r.freq, r.regular) = match self.beat {
            Some(Beat::Regular(p)) => (1.0 / p, true),
            Some(Beat::Irregular(_)) => (0.0, false),
            None => (0.0, true),
        };
        Ok((r, w))
    }

    /// The powers over the whole of `w`: per part the voltage times the current of each element of its model, sources included (an IC's
    /// loss is what goes in at its pins less what comes out). Returns what the coils and capacitors took in (W): stored, or given back.
    fn read(&self, w: &TranResult, r: &mut SettleReading) -> f64 {
        let n = w.time.len();
        let span = w.time[n - 1] - w.time[0];
        let volts: Vec<Option<&[f64]>> = self.c.names.iter().map(|x| w.signal(&format!("V({x})")).map(|s| s.values.as_slice())).collect();
        let at = |node: usize, k: usize| volts[node].map_or(0.0, |v| v[k]);
        let mut parts: std::collections::BTreeMap<&str, f64> = Default::default();
        let mut stored = 0.0;
        for e in &self.c.elements {
            let Some(i) = w.signal(&format!("I({})", e.name())) else { continue };
            let mut into = vec![];
            terminals_of(e, 1.0, |node, sign| into.push((node, sign)));
            if into.is_empty() {
                continue;
            }
            // what the element takes in: minus the voltage of each terminal times the current it puts into the net there
            let u: Vec<f64> = (0..n).map(|k| -into.iter().map(|(node, sign)| sign * at(*node, k)).sum::<f64>()).collect();
            let y = &i.values;
            // the product of two straight lines, exactly
            let sum: f64 = (1..n).map(|k| (w.time[k] - w.time[k - 1]) * (u[k - 1] * y[k - 1] / 3.0 + (u[k - 1] * y[k] + u[k] * y[k - 1]) / 6.0 + u[k] * y[k] / 3.0)).sum();
            // an ideal coil or capacitor heats nothing: over whole periods this is what the run still stores, and what the corners of
            // the switching node lose between two samples
            if matches!(e, Element::Inductor { .. } | Element::Capacitor { .. } | Element::ChargeCap { .. }) {
                stored += sum / span;
                continue;
            }
            *parts.entry(if crate::is_board_wiring(e.name()) { "基板の銅" } else { part_of(e.name()) }).or_default() += sum / span;
        }
        let source = |p: &str| self.c.elements.iter().any(|e| e.name() == p && matches!(e, Element::VSource { .. } | Element::ISource { .. }));
        let candidates = load_candidates(self.c);
        let mut loads: Vec<LoadReading> = vec![];
        for (p, watts) in &parts {
            let named = self.s.loads.iter().any(|l| l.eq_ignore_ascii_case(p));
            let charged = source(p) && *watts > 0.0 && self.c.elements.iter().any(|e| e.name() == *p && matches!(e, Element::VSource { .. }));
            if !(named || (self.s.loads.is_empty() && *watts > 0.0 && (charged || candidates.iter().any(|c| c == p)))) {
                continue;
            }
            // the net it hangs on, and the voltage across it when it is a plain part
            let e = self.c.elements.iter().filter(|e| part_of(e.name()) == *p).find(|e| ends(e).is_some());
            let (net, v) = match e.and_then(ends) {
                Some((a, b)) if b == 0 || a == 0 => (a + b, self.between(w, (a + b, 0))),
                Some((a, b)) => (a, self.between(w, (a, b))),
                None => (0, vec![0.0; n]),
            };
            let (mean, lo, hi) = mean_range(&w.time, &v, w.time[0], w.time[n - 1]);
            loads.push(LoadReading { part: p.to_string(), net: self.c.names[net].clone(), volts: mean, amps: if mean != 0.0 { watts / mean } else { 0.0 }, watts: *watts, ripple: hi - lo });
        }
        if self.s.loads.is_empty() {
            // not the snubbers and dividers: a steady voltage, and a good share of the power
            loads.retain(|l| l.volts.abs() > 0.5 * l.ripple);
            let most = loads.iter().map(|l| l.watts).fold(0.0, f64::max);
            loads.retain(|l| l.watts > 0.1 * most);
        }
        loads.sort_by(|a, b| b.watts.total_cmp(&a.watts));
        r.inputs = parts.iter().filter(|(p, x)| source(p) && **x < 0.0 && !loads.iter().any(|l| l.part == **p)).map(|(p, x)| (p.to_string(), -x)).collect();
        r.inputs.sort_by(|a, b| b.1.total_cmp(&a.1));
        r.p_in = r.inputs.iter().map(|x| x.1).sum();
        r.p_out = loads.iter().map(|l| l.watts).sum();
        r.losses = parts.iter().filter(|(p, x)| x.abs() > 1e-6 * r.p_in && !loads.iter().any(|l| l.part == **p) && !r.inputs.iter().any(|i| i.0 == **p)).map(|(p, x)| (p.to_string(), *x)).collect();
        r.losses.sort_by(|a, b| b.1.total_cmp(&a.1));
        // the switching parts share those corners with the coil: with it their sum is what goes in less what comes out
        let switching = |p: &str| self.c.elements.iter().any(|e| part_of(e.name()) == p && !matches!(e, Element::Resistor { .. } | Element::Inductor { .. } | Element::Capacitor { .. }));
        let hot: f64 = r.losses.iter().filter(|(p, x)| *x > 0.0 && switching(p)).map(|x| x.1).sum();
        if hot > 0.0 && hot + stored > 0.0 {
            r.losses.iter_mut().filter(|(p, x)| *x > 0.0 && switching(p)).for_each(|x| x.1 *= 1.0 + stored / hot);
        } else if let Some(i) = r.inputs.first_mut() {
            // nothing switches but the source itself (a pulse straight into the coil): the corners are its own
            i.1 -= stored;
            r.p_in -= stored;
        }
        r.rest = r.p_in - r.p_out - r.losses.iter().map(|x| x.1).sum::<f64>();
        r.efficiency = if loads.is_empty() { None } else { crate::efficiency(r.p_in, r.p_out) };
        r.loads = loads;
        stored
    }
}

/// Solves until the circuit has settled and reads its last periods; the waveforms of those, from time 0 on.
pub fn settle(c: &Circuit, s: &SettleSettings, watch: Option<Arc<TranWatch>>) -> Result<(SettleReading, TranResult), SimError> {
    let mut f = Follower::new(c, s, watch)?;
    let (r, mut w) = f.settle()?;
    let t0 = w.time[0];
    w.time.iter_mut().for_each(|t| *t -= t0);
    w.warnings = f.run.finish().warnings;
    Ok((r, w))
}

#[derive(Clone, Debug)]
pub struct EfficiencySettings {
    pub base: SettleSettings,
    /// The load currents (A).
    pub amps: Vec<f64>,
    /// The input source and its voltages; none: as drawn.
    pub input: Option<(String, Vec<f64>)>,
}

/// One input voltage: the reading at each load current, in the order of `EfficiencySettings::amps`.
#[derive(Clone, Debug)]
pub struct EfficiencyCurve {
    pub vin: Option<f64>,
    pub points: Vec<(f64, Result<SettleReading, String>)>,
}

#[derive(Clone, Debug)]
pub struct EfficiencySweep {
    /// The load that was moved.
    pub load: String,
    pub curves: Vec<EfficiencyCurve>,
}

/// A tenth of the load to all of it, evenly on a logarithmic axis.
pub fn usual_amps(full: f64) -> Vec<f64> {
    [0.1, 0.2, 0.3, 0.5, 0.7, 1.0].iter().map(|x| x * full).collect()
}

/// The efficiency against the load current, a curve per input voltage. The circuit settles once with its own load; from there the load
/// goes from the heaviest to the lightest, each point from the settled state of the one before. The input voltages run in parallel. `watch` stops them all.
pub fn efficiency_sweep(c: &Circuit, s: &EfficiencySettings, watch: Option<Arc<TranWatch>>) -> Result<EfficiencySweep, SimError> {
    let invalid = |m: String| SimError::Invalid(m);
    if s.amps.iter().any(|a| !(a.is_finite() && *a > 0.0)) {
        return Err(invalid("負荷の電流は、0 より大きい数で入れてください".into()));
    }
    let inputs: Vec<Option<f64>> = s.input.as_ref().map_or(vec![None], |(_, v)| v.iter().map(|x| Some(*x)).collect());
    let with_input = |v: Option<f64>| -> Result<Circuit, SimError> {
        let mut c = c.clone();
        if let (Some(v), Some((name, _))) = (v, &s.input) {
            let e = c.elements.iter_mut().find(|e| e.name().eq_ignore_ascii_case(name));
            let Some(Element::VSource { wave, .. }) = e else { return Err(invalid(format!("入力の電源 {name} が、回路にありません"))) };
            *wave = Waveform::Dc(v);
        }
        Ok(c)
    };
    type Curve = Result<(String, EfficiencyCurve), SimError>;
    let curves: Vec<Curve> = crate::par_map(&inputs, |vin| {
        let c = with_input(*vin)?;
        let mut f = Follower::new(&c, &s.base, watch.clone())?;
        let (first, _) = f.settle()?;
        let load = first.loads.iter().find(|l| c.elements.iter().any(|e| e.name() == l.part && matches!(e, Element::Resistor { .. } | Element::ISource { .. })));
        let load = load.ok_or_else(|| invalid("電流を振る負荷 (GND との間の抵抗か電流源) が見つかりません。負荷の部品を選んでください".into()))?.clone();
        let amps = if s.amps.is_empty() { usual_amps(load.amps.abs()) } else { s.amps.clone() };
        let e = c.elements.iter().find(|e| e.name() == load.part).expect("found above");
        let mut order: Vec<usize> = (0..amps.len()).collect();
        order.sort_by(|a, b| amps[*b].total_cmp(&amps[*a]));
        let mut points: Vec<Option<(f64, Result<SettleReading, String>)>> = vec![None; amps.len()];
        for k in order {
            if watch.as_ref().is_some_and(|w| w.stop.load(std::sync::atomic::Ordering::Relaxed)) {
                return Err(invalid(crate::TRAN_STOPPED.into()));
            }
            match e {
                Element::ISource { wave, .. } => {
                    f.run.set_source(&load.part, Waveform::Dc(amps[k].copysign(wave.dc_value())));
                }
                _ => {
                    f.run.set_resistance(&load.part, load.volts.abs() / amps[k]);
                }
            }
            let mut r = f.settle().map(|(r, _)| r).map_err(|e| e.to_string());
            // a resistor draws the current asked for only when the voltage is as it was: once more with the voltage it has now
            if let (Element::Resistor { .. }, Ok(p)) = (e, &r)
                && let Some(l) = p.loads.iter().find(|l| l.part == load.part)
                && l.volts != 0.0
                && (l.amps.abs() / amps[k] - 1.0).abs() > 0.01
            {
                f.run.set_resistance(&load.part, l.volts.abs() / amps[k]);
                r = f.settle().map(|(r, _)| r).map_err(|e| e.to_string());
            }
            let failed = r.is_err();
            points[k] = Some((amps[k], r));
            if failed {
                // the run cannot go on from a step that did not converge: from the start again
                f = Follower::new(&c, &s.base, watch.clone())?;
            }
        }
        Ok((load.part.clone(), EfficiencyCurve { vin: *vin, points: points.into_iter().flatten().collect() }))
    });
    let mut out = EfficiencySweep { load: String::new(), curves: vec![] };
    for c in curves {
        let (load, curve) = c?;
        out.load = load;
        out.curves.push(curve);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn example(name: &str) -> Circuit {
        let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples").join(format!("{name}.schjson"));
        let sch: sch_core::Schematic = serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap();
        crate::from_schematic(&sch).unwrap()
    }

    /// Speed and answers against the plain run: `cargo test -p sim-core --release settle_bench -- --ignored --nocapture`.
    #[test]
    #[ignore = "a measurement, minutes long"]
    fn settle_bench() {
        let only = std::env::var("ONLY").unwrap_or_default();
        for (name, tstep, long) in [("buck_converter", 50e-9, 40e-3), ("buck_tps62933", 40e-9, 6e-3), ("buck_lm2596", 100e-9, 6e-3), ("buck_mp1584", 20e-9, 6e-3), ("boost_mc34063", 100e-9, 40e-3)] {
            if !name.contains(&only) {
                continue;
            }
            let c = example(name);
            let clock = std::time::Instant::now();
            let s = SettleSettings { tstep, ..Default::default() };
            let r = match settle(&c, &s, None) {
                Ok((r, _)) => r,
                Err(e) => {
                    println!("== {name}: {e} {:.2} s", clock.elapsed().as_secs_f64());
                    continue;
                }
            };
            println!("== {name}: {:.2} s, {:?}", clock.elapsed().as_secs_f64(), r);
            let clock = std::time::Instant::now();
            let w = crate::transient(&c, &TranSettings { tstop: long, tstep, uic: true }).unwrap();
            let p = r.freq.recip();
            let k = (long * 0.2 / p).floor() * p;
            for l in &r.loads {
                let v = &w.signal(&format!("V({})", l.net)).unwrap().values;
                let at = |t1: f64| mean_range(&w.time, v, t1 - 20.0 * p, t1).0;
                println!("   plain {:.2} s: {} mean {:.5} (last 20 %), {:.5} at the time it was called settled", clock.elapsed().as_secs_f64(), l.net, mean_range(&w.time, v, long - k, long).0, at(r.solved.min(long)));
            }
        }
    }

    /// 10 V chopped to a duty of a half at 100 kHz into 100 µH, 22 µF (`cap` across the input) and 10 Ω, with 0.1 Ω in the coil's path.
    fn chopper(cap: bool) -> Circuit {
        let mut c = Circuit::new();
        let (vin, gate, sw, x, out) = (c.node("VIN"), c.node("G"), c.node("SW"), c.node("X"), c.node("OUT"));
        c.add(Element::vdc("V1", vin, 0, 10.0));
        c.add(Element::VSource { name: "V2".into(), p: gate, n: 0, wave: Waveform::Pulse { v1: 0.0, v2: 5.0, td: 0.0, tr: 50e-9, tf: 50e-9, pw: 4.95e-6, per: 10e-6 }, ac: None });
        let model = crate::SwitchModel { ron: 0.05, roff: 1e6, vt: 2.5, vw: 0.5 };
        c.add(Element::Switch { name: "S1".into(), a: vin, b: sw, cp: gate, cn: 0, model });
        c.add(Element::Diode { name: "D1".into(), a: 0, k: sw, model: crate::DiodeModel::default() });
        c.add(Element::Inductor { name: "L1".into(), a: sw, b: x, l: 100e-6 });
        c.add(Element::Resistor { name: "R1".into(), a: x, b: out, r: 0.1 });
        c.add(Element::Capacitor { name: "C1".into(), a: out, b: 0, c: 22e-6 });
        c.add(Element::Resistor { name: "R2".into(), a: out, b: 0, r: 10.0 });
        if cap {
            c.add(Element::Capacitor { name: "C2".into(), a: vin, b: 0, c: 10e-6 });
        }
        c
    }

    #[test]
    fn a_chopper_settles_and_its_powers_add_up() {
        let s = SettleSettings { tstep: 200e-9, limit: 10e-3, ..Default::default() };
        let (r, w) = settle(&chopper(false), &s, None).unwrap();
        assert!(r.settled && r.regular && (r.freq / 100e3 - 1.0).abs() < 1e-6, "{r:?}");
        assert!(r.solved < 8e-3 && w.time[0] == 0.0, "{r:?}");
        // the load is the 10 ohm resistor, the coil's 0.1 ohm is a loss: I squared R
        assert_eq!(r.loads.len(), 1);
        let l = &r.loads[0];
        assert_eq!((l.part.as_str(), l.net.as_str()), ("R2", "OUT"));
        let r1 = r.losses.iter().find(|x| x.0 == "R1").unwrap().1;
        assert!((r1 / (0.1 * l.amps * l.amps) - 1.0).abs() < 0.1, "{r:?}");
        assert!(r.rest.abs() < 1e-3 * r.p_in, "{r:?}");
        let e = r.efficiency.unwrap();
        assert!((0.8..0.97).contains(&e), "{r:?}");
        // a capacitor straight across the source changes nothing
        let (q, _) = settle(&chopper(true), &s, None).unwrap();
        assert!((q.p_in / r.p_in - 1.0).abs() < 5e-3, "{q:?} {r:?}");
    }

    #[test]
    fn a_sweep_reaches_each_load_current_from_the_point_before() {
        let base = SettleSettings { tstep: 200e-9, limit: 10e-3, ..Default::default() };
        let s = EfficiencySettings { base, amps: vec![0.2, 0.4], input: Some(("V1".into(), vec![10.0, 12.0])) };
        let r = efficiency_sweep(&chopper(false), &s, None).unwrap();
        assert_eq!((r.load.as_str(), r.curves.len()), ("R2", 2));
        let amps = |i: usize| r.curves[0].points[i].1.as_ref().unwrap().loads[0].amps;
        assert!((amps(0) - 0.2).abs() < 0.004 && (amps(1) - 0.4).abs() < 0.008);
        let volts = |k: usize, i: usize| r.curves[k].points[i].1.as_ref().unwrap().loads[0].volts;
        assert!(volts(0, 0) > volts(0, 1) && volts(1, 0) > volts(0, 0) + 0.8);
        assert!(r.curves.iter().flat_map(|c| &c.points).all(|p| p.1.as_ref().unwrap().settled));
        // the source that does not exist is named
        let s = EfficiencySettings { input: Some(("V9".into(), vec![1.0])), ..s };
        assert!(efficiency_sweep(&chopper(false), &s, None).unwrap_err().to_string().contains("V9"));
    }

    #[test]
    fn the_beat_is_the_whole_period_of_a_coil_that_rings() {
        // on 20 %, off 30 %, then ringing that crosses the thresholds again
        let p = 2e-6;
        let t: Vec<f64> = (0..40_000).map(|k| k as f64 * 1e-9).collect();
        let v: Vec<f64> = t
            .iter()
            .map(|t| match (t / p).fract() {
                x if x < 0.2 => 7.0,
                x if x < 0.5 => -5.0,
                x => 5.0 * ((x - 0.5) * 50.0).sin(),
            })
            .collect();
        let Some(Beat::Regular(q)) = beat_of(&t, &v) else { panic!("{:?}", beat_of(&t, &v)) };
        assert!((q / p - 1.0).abs() < 1e-3, "{q}");
        assert_eq!(beat_of(&t, &vec![1.0; t.len()]), None);
    }

    #[test]
    #[ignore = "a measurement, minutes long"]
    fn sweep_bench() {
        for (name, tstep) in [("buck_tps62933", 40e-9), ("buck_lm2596", 100e-9)] {
            let c = example(name);
            let clock = std::time::Instant::now();
            let base = SettleSettings { tstep, ..Default::default() };
            let s = EfficiencySettings { base: base.clone(), amps: vec![], input: None };
            let r = efficiency_sweep(&c, &s, None).unwrap();
            println!("== {name}: {:.2} s", clock.elapsed().as_secs_f64());
            for (a, p) in &r.curves[0].points {
                let p = p.as_ref().unwrap();
                println!("  {a:.3} A: {} {:.3} % V {:.4} f {:.0} regular {} solved {:.2e} drift {:.1e} {} rest {:.2e} {:?}", p.settled, 100.0 * p.efficiency.unwrap(), p.loads[0].volts, p.freq, p.regular, p.solved, p.drift, p.drift_of, p.rest, p.losses);
                // the same point from the start
                let clock = std::time::Instant::now();
                let mut c2 = c.clone();
                for e in &mut c2.elements {
                    if let Element::ISource { name, wave, .. } = e
                        && *name == r.load
                    {
                        *wave = Waveform::Dc(a.copysign(wave.dc_value()));
                    }
                }
                let (q, _) = settle(&c2, &base, None).unwrap();
                println!("      alone: {:.3} % V {:.4} {:.2} s solved {:.2e}", 100.0 * q.efficiency.unwrap(), q.loads[0].volts, clock.elapsed().as_secs_f64(), q.solved);
            }
        }
    }
}
