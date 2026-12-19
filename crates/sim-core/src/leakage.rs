//! Leakage over a dirty board: how small a resistance between a net that carries a high voltage and a transistor's gate or base has to
//! be before the circuit breaks. Dust, salt, insects' droppings and the film of moisture on an outdoor unit's board lower the surface
//! resistance from thousands of MΩ to MΩ and below; a gate held down only by 10 kΩ next to a 280 V bus then rises by itself, and the
//! next ordinary switching of the other transistor is a shoot-through.
//!
//! The check runs the transient of the schematic once as it is, then for each pair (a net near the top voltage, a transistor's control
//! net) puts a resistor between them and looks for a new finding of `tran_ratings::check_peaks` at the `Over` level (a junction past its
//! maximum, a current far past the rating, or a loss that goes on). The resistance is searched on an E3-like ladder from 10 MΩ down to
//! 1 kΩ by halving: a few runs a pair, assuming a smaller resistance never does less harm. The answer is the largest resistance that breaks
//! something: the larger, the weaker the spot.

use crate::circuit::{Circuit, Element};
use crate::par::par_map_progress;
use crate::ratings::RatingLevel;
use crate::tran::{TranResult, TranSettings};
use sch_core::Schematic;
use std::collections::BTreeSet;
use std::sync::atomic::{AtomicBool, AtomicUsize};

/// The leak resistances tried (Ω), largest (cleanest) first.
pub const LADDER: [f64; 13] = [10e6, 4.7e6, 2.2e6, 1e6, 470e3, 220e3, 100e3, 47e3, 22e3, 10e3, 4.7e3, 2.2e3, 1e3];

/// The high-voltage nets taken by themselves: those whose peak reaches half the circuit's highest (and 5 V at least), at most this many.
pub const MAX_SOURCES: usize = 4;

#[derive(Clone, Debug)]
pub struct LeakSettings {
    pub tran: TranSettings,
    /// The nets the leak comes from; empty: the highest-voltage nets of the run (`MAX_SOURCES`).
    pub from: Vec<String>,
    /// The nets it leaks into; empty: every transistor's gate and base.
    pub to: Vec<String>,
}

/// One place a leak could come in.
#[derive(Clone, Debug, PartialEq)]
pub struct LeakPath {
    /// The net it comes from, and the highest voltage that net reaches in the run (V).
    pub from: String,
    pub from_volts: f64,
    /// The net it leaks into, and the transistor whose gate or base that is.
    pub to: String,
    pub part: String,
    /// The largest resistance that breaks something (Ω): `None` when even 1 kΩ does not.
    pub threshold: Option<f64>,
    /// What breaks at that resistance (the first new finding), and which part.
    pub finding: Option<String>,
    pub broken: Option<String>,
    /// Runs that did not finish (the solver gave up) and were taken as harmless.
    pub failed_runs: usize,
}

impl LeakPath {
    /// The leak current at the threshold (A): the net's peak voltage over the resistance, roughly.
    pub fn current(&self) -> Option<f64> {
        self.threshold.map(|r| self.from_volts / r)
    }
}

#[derive(Clone, Debug)]
pub struct LeakReport {
    /// Weakest first (largest threshold); the pairs no leak breaks at the end.
    pub paths: Vec<LeakPath>,
    /// Findings the circuit has already without any leak (they are not counted against a leak).
    pub baseline: Vec<String>,
    /// Each net's highest voltage in the run without a leak (V), largest first: what the board's copper holds (`pcb_core::surfleak`).
    pub peaks: Vec<(String, f64)>,
    /// For each gate or base: the nets its drive feeds it through a resistor from, high-impedance while off (not a guard on the board).
    pub drive_nets: Vec<(String, Vec<String>)>,
    /// For each gate or base: every net's largest voltage from the transistor's source or emitter in the run, in the direction that
    /// turns it on (V): what pushes a leak into that gate (the source itself is at 0, and so is the ground under a high side).
    pub gate_volts: Vec<(String, Vec<(String, f64)>)>,
}

/// The node of a transistor's control terminal, as a net of the schematic: the gate or base of its main element, or, when that is a node
/// inside its model, the outside node a resistor (the gate resistance) joins it to.
fn control_net(c: &Circuit, refdes: &str) -> Option<String> {
    let e = crate::ratings::main_element_names(refdes).iter().find_map(|n| c.elements.iter().find(|e| e.name() == n))?;
    let g = match e {
        Element::Mosfet { g, .. } => *g,
        Element::Bjt { b, .. } => *b,
        _ => return None,
    };
    let inside = |i: usize| c.names[i].contains('.');
    if g == 0 {
        return None;
    }
    if !inside(g) {
        return Some(c.names[g].clone());
    }
    c.elements.iter().find_map(|e| match e {
        Element::Resistor { a, b, .. } if *a == g && *b != 0 && !inside(*b) => Some(c.names[*b].clone()),
        Element::Resistor { a, b, .. } if *b == g && *a != 0 && !inside(*a) => Some(c.names[*a].clone()),
        _ => None,
    })
}

/// The nets a gate or base is fed from through a resistor that are not held by anything: the driver's side of the gate resistor
/// (a transistor's collector, a logic output) is high-impedance while it is off, so a leak onto it reaches the gate as well. Ground,
/// the transistor's own source or emitter and the nets a voltage source holds are left out: those take a leak away (a guard).
pub fn drive_nets(c: &Circuit, part: &str, gate: &str) -> Vec<String> {
    let Some(g) = c.find_node(gate) else { return vec![] };
    let main = crate::ratings::main_element_names(part).iter().find_map(|n| c.elements.iter().find(|e| e.name() == n));
    let reference = match main {
        Some(Element::Mosfet { s, .. }) => Some(*s),
        Some(Element::Bjt { e, .. }) => Some(*e),
        _ => None,
    };
    let held = |n: usize| {
        n == 0
            || Some(n) == reference
            || c.elements.iter().any(|e| matches!(e, Element::VSource { p, n: m, .. } if *p == n || *m == n))
    };
    let mut out: Vec<String> = c
        .elements
        .iter()
        .filter_map(|e| match e {
            Element::Resistor { a, b, .. } if *a == g => Some(*b),
            Element::Resistor { a, b, .. } if *b == g => Some(*a),
            _ => None,
        })
        .filter(|&n| !held(n) && !c.names[n].contains('.'))
        .map(|n| c.names[n].clone())
        .collect();
    out.sort();
    out.dedup();
    out
}

/// The outside node of a transistor's source or emitter (through the model's source resistance when that node is inside it), and
/// the way its gate turns it on: +1 when it rises above the source (n-channel, NPN), −1 when it falls below (p-channel, PNP).
fn reference_node(c: &Circuit, part: &str) -> Option<(usize, f64)> {
    let e = crate::ratings::main_element_names(part).iter().find_map(|n| c.elements.iter().find(|e| e.name() == n))?;
    let (r, sign) = match e {
        Element::Mosfet { s, model, .. } => (*s, if model.pmos { -1.0 } else { 1.0 }),
        Element::Bjt { e, model, .. } => (*e, if model.pnp { -1.0 } else { 1.0 }),
        _ => return None,
    };
    if r == 0 || !c.names[r].contains('.') {
        return Some((r, sign));
    }
    c.elements.iter().find_map(|e| match e {
        Element::Resistor { a, b, .. } if *a == r && !c.names[*b].contains('.') => Some((*b, sign)),
        Element::Resistor { a, b, .. } if *b == r && !c.names[*a].contains('.') => Some((*a, sign)),
        _ => None,
    })
}

/// Each outside net's largest voltage from the transistor's source or emitter over the run in the direction that turns it on (V; 0
/// for a net that only ever pulls it off, like the ground under a high side's source), largest first.
pub fn volts_from_reference(c: &Circuit, tr: &TranResult, part: &str) -> Vec<(String, f64)> {
    let (r, sign) = reference_node(c, part).unwrap_or((0, 1.0));
    let wave = |n: usize| if n == 0 { None } else { tr.signal(&format!("V({})", c.names[n])).map(|s| s.values.clone()) };
    let base = wave(r);
    let mut out: Vec<(String, f64)> = (1..c.names.len())
        .filter(|&n| !c.names[n].contains('.'))
        .filter_map(|n| {
            let v = wave(n)?;
            let m = v.iter().enumerate().fold(0.0_f64, |m, (k, x)| m.max(sign * (x - base.as_ref().map_or(0.0, |b| b.get(k).copied().unwrap_or(0.0)))));
            Some((c.names[n].clone(), m))
        })
        .collect();
    out.sort_by(|a, b| b.1.total_cmp(&a.1));
    out
}

/// The transistors of the schematic and their control nets.
pub fn control_nets(sch: &Schematic, c: &Circuit) -> Vec<(String, String)> {
    sch.flat().components.iter().filter_map(|comp| control_net(c, &comp.refdes).map(|n| (n, comp.refdes.clone()))).collect()
}

/// The highest peak voltage of each outside net in the run (V, by size), largest first.
pub fn net_peaks(c: &Circuit, tr: &TranResult) -> Vec<(String, f64)> {
    let mut out: Vec<(String, f64)> = c
        .names
        .iter()
        .skip(1)
        .filter(|n| !n.contains('.'))
        .filter_map(|n| tr.signal(&format!("V({n})")).map(|s| (n.clone(), s.values.iter().fold(0.0_f64, |m, v| m.max(v.abs())))))
        .collect();
    out.sort_by(|a, b| b.1.total_cmp(&a.1));
    out
}

/// The over-the-limit findings of a run, as (part, message).
fn overs(sch: &Schematic, c: &Circuit, tr: &TranResult) -> Vec<(String, String)> {
    crate::tran_ratings::check_peaks(sch, c, tr).into_iter().filter(|p| p.level == RatingLevel::Over).map(|p| (p.refdes, p.message)).collect()
}

/// `c` with a resistor `r` between the nodes `a` and `b`.
pub fn with_leak(c: &Circuit, a: usize, b: usize, r: f64) -> Circuit {
    let mut out = c.clone();
    out.elements.push(Element::Resistor { name: "RLEAK".into(), a, b, r });
    out
}

/// The pieces a leak run is solved in. After each, a new finding past the limit ends the run: a peak, a temperature reached or a
/// current past its rating stays reached whatever comes later. A loss that goes on at the end of the run is judged on the whole run only.
const PIECES: usize = 8;

/// What breaks in `leaky` (the first over-the-limit finding the circuit does not have without the leak), solving it in `PIECES` and
/// stopping at the first piece that shows one; `Err` when the solver gave up (taken as harmless, and counted).
fn breaks_with(sch: &Schematic, leaky: &Circuit, s: &TranSettings, already: &BTreeSet<String>) -> Run {
    let mut run = crate::tran::TranRun::start(leaky, s, None).map_err(|_| ())?;
    let mut acc: Option<TranResult> = None;
    for k in 1..=PIECES {
        run.advance_to(s.tstop * k as f64 / PIECES as f64).map_err(|_| ())?;
        let piece = run.drain();
        match &mut acc {
            None => acc = Some(piece),
            Some(all) => {
                all.time.extend(piece.time);
                for (sig, more) in all.signals.iter_mut().zip(piece.signals) {
                    sig.values.extend(more.values);
                }
            }
        }
        let tr = acc.as_ref().expect("a piece");
        let end = k == PIECES;
        let hit = crate::tran_ratings::check_peaks(sch, leaky, tr)
            .into_iter()
            .filter(|p| p.level == RatingLevel::Over && !already.contains(&p.refdes))
            .find(|p| end || !p.message.contains(crate::tran_ratings::LASTING));
        if let Some(p) = hit {
            return Ok(Some((p.refdes, p.message)));
        }
    }
    Ok(None)
}

/// One leak run's answer: what breaks (part, finding), nothing, or `Err` when the solver gave up.
type Run = Result<Option<(String, String)>, ()>;

/// One pair's search on `LADDER` (see `leak_check_progress`).
struct Search {
    lo: i64,
    hi: i64,
    hit: Option<(String, String)>,
    failed: usize,
    /// No run yet: the first round tries the smallest resistance (most pairs do not break even there, and are done in one run).
    first: bool,
}

impl Search {
    fn new() -> Search {
        Search { lo: -1, hi: LADDER.len() as i64, hit: None, failed: 0, first: true }
    }

    fn done(&self) -> bool {
        self.hi - self.lo <= 1
    }

    /// What breaks at the largest resistance that does, if any does.
    fn found(&self) -> Option<&(String, String)> {
        self.hit.as_ref().filter(|_| self.hi < LADDER.len() as i64)
    }

    /// The rungs to run this round, `per` of them (spread over the open stretch, in order).
    fn probes(&self, per: usize) -> Vec<usize> {
        let last = LADDER.len() as i64 - 1;
        let (lo, hi, n) = if self.first { (self.lo, last, per - 1) } else { (self.lo, self.hi, per) };
        let mut out: Vec<i64> = (1..=n as i64).map(|j| lo + ((hi - lo) * j + n as i64 / 2) / (n as i64 + 1)).filter(|&i| i > lo && i < hi).collect();
        if self.first {
            out.push(last);
        }
        if out.is_empty() {
            out.push((lo + hi) / 2);
        }
        out.sort_unstable();
        out.dedup();
        out.into_iter().map(|i| i as usize).collect()
    }

    /// Takes a round's runs: the smallest rung that broke is the new `hi`, the largest below it that did not the new `lo`.
    fn take(&mut self, runs: &[(usize, Run)]) {
        for (_, r) in runs {
            if r.is_err() {
                self.failed += 1;
            }
        }
        if let Some((i, Ok(Some(h)))) = runs.iter().filter(|(_, r)| matches!(r, Ok(Some(_)))).min_by_key(|(i, _)| *i)
            && (*i as i64) < self.hi
        {
            self.hi = *i as i64;
            self.hit = Some(h.clone());
        }
        if let Some(i) = runs.iter().filter(|(i, r)| !matches!(r, Ok(Some(_))) && (*i as i64) < self.hi).map(|(i, _)| *i as i64).max() {
            self.lo = self.lo.max(i);
        }
        if self.first && self.hi == LADDER.len() as i64 {
            // not even the smallest resistance breaks it
            self.lo = self.hi - 1;
        }
        self.first = false;
    }
}

/// Every pair checked, `done` counting the finished pairs (for a progress bar) and `cancel` stopping the ones not begun.
pub fn leak_check_progress(sch: &Schematic, c: &Circuit, s: &LeakSettings, done: &AtomicUsize, cancel: &AtomicBool) -> Result<LeakReport, String> {
    let base = crate::transient(c, &s.tran).map_err(|e| format!("漏れのない回路の過渡解析ができませんでした: {e}"))?;
    let base_overs = overs(sch, c, &base);
    let already: BTreeSet<String> = base_overs.iter().map(|(r, _)| r.clone()).collect();
    let peaks = net_peaks(c, &base);
    let top = peaks.first().map_or(0.0, |p| p.1);
    let find = |name: &str| peaks.iter().find(|p| p.0.eq_ignore_ascii_case(name)).cloned();
    let controls = control_nets(sch, c);
    let sources: Vec<(String, f64)> = if s.from.is_empty() {
        // a gate or base is where a leak goes, not where it comes from (a high side's gate rides on its source: the bus is the one to name)
        peaks.iter().filter(|p| p.1 >= 5.0 && p.1 >= 0.5 * top && !controls.iter().any(|(n, _)| n.eq_ignore_ascii_case(&p.0))).take(MAX_SOURCES).cloned().collect()
    } else {
        s.from.iter().map(|n| find(n).ok_or_else(|| format!("ネット {n} が見つかりません"))).collect::<Result<_, _>>()?
    };
    if sources.is_empty() {
        return Err("5 V を超える電圧のネットがありません。漏れで困るほどの電圧がない回路です".into());
    }
    let weak: Vec<(String, String)> = {
        let all = controls;
        if s.to.is_empty() {
            all
        } else {
            s.to.iter()
                .map(|n| all.iter().find(|(net, _)| net.eq_ignore_ascii_case(n)).cloned().unwrap_or_else(|| (n.clone(), String::new())))
                .collect()
        }
    };
    if weak.is_empty() {
        return Err("トランジスタ (MOSFET・バイポーラ) のゲート・ベースがありません".into());
    }
    let mut pairs: Vec<(String, f64, String, String)> = vec![];
    for (src, v) in &sources {
        for (net, part) in &weak {
            if !src.eq_ignore_ascii_case(net) && !pairs.iter().any(|p| p.0 == *src && p.2.eq_ignore_ascii_case(net)) {
                pairs.push((src.clone(), *v, net.clone(), part.clone()));
            }
        }
    }
    // each pair's search for the largest resistance that breaks, on its own (a pair whose runs are slow keeps no other waiting): every
    // round runs a few rungs of the pair at once when the cores outnumber the pairs, so a check of few pairs is not a long row of
    // runs one after the other
    let per = (std::thread::available_parallelism().map_or(1, |n| n.get()) / pairs.len().max(1)).max(1);
    let results = par_map_progress(
        &pairs,
        |(src, volts, net, part)| {
            let mut path = LeakPath { from: src.clone(), from_volts: *volts, to: net.clone(), part: part.clone(), threshold: None, finding: None, broken: None, failed_runs: 0 };
            let (Some(a), Some(b)) = (c.find_node(src), c.find_node(net)) else { return Some(path) };
            let mut x = Search::new();
            while !x.done() {
                let probes = x.probes(per);
                let runs = par_map_progress(&probes, |&i| breaks_with(sch, &with_leak(c, a, b, LADDER[i]), &s.tran, &already), &AtomicUsize::new(0), cancel);
                if runs.iter().any(Option::is_none) {
                    return None;
                }
                let runs: Vec<(usize, Run)> = probes.into_iter().zip(runs.into_iter().flatten()).collect();
                x.take(&runs);
            }
            if let Some(hit) = x.found() {
                path.threshold = Some(LADDER[x.hi as usize]);
                path.broken = Some(hit.0.clone());
                path.finding = Some(hit.1.clone());
            }
            path.failed_runs = x.failed;
            Some(path)
        },
        done,
        cancel,
    );
    let mut paths: Vec<LeakPath> = results.into_iter().flatten().flatten().collect();
    paths.sort_by(|a, b| b.threshold.unwrap_or(0.0).total_cmp(&a.threshold.unwrap_or(0.0)).then(b.from_volts.total_cmp(&a.from_volts)));
    let drive_nets = weak.iter().map(|(net, part)| (net.clone(), drive_nets(c, part, net))).collect();
    let gate_volts = weak.iter().map(|(net, part)| (net.clone(), volts_from_reference(c, &base, part))).collect();
    Ok(LeakReport { paths, baseline: base_overs.into_iter().map(|(r, m)| format!("{r}: {m}")).collect(), peaks, drive_nets, gate_volts })
}

/// `leak_check_progress` without a progress count.
pub fn leak_check(sch: &Schematic, c: &Circuit, s: &LeakSettings) -> Result<LeakReport, String> {
    leak_check_progress(sch, c, s, &AtomicUsize::new(0), &AtomicBool::new(false))
}

/// How many pairs `leak_check` will run (for a progress bar): known only after the first run, so an estimate from the schematic.
pub fn pair_estimate(sch: &Schematic, c: &Circuit, s: &LeakSettings) -> usize {
    let weak = if s.to.is_empty() { control_nets(sch, c).len() } else { s.to.len() };
    let sources = if s.from.is_empty() { MAX_SOURCES } else { s.from.len() };
    weak * sources
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The search finds the same rung as one run after the other would, however many rungs a round runs, for every place the
    /// break can start (and none), in a few rounds; a pair that does not break at the smallest resistance is done in one round.
    #[test]
    fn the_rounds_find_the_largest_resistance_that_breaks() {
        let n = LADDER.len();
        for per in 1..=8 {
            for first_break in 0..=n {
                // rungs from `first_break` on (smaller resistances) break
                let mut x = Search::new();
                let mut rounds = 0;
                while !x.done() {
                    let probes = x.probes(per);
                    assert!(!probes.is_empty() && probes.len() <= per.max(1), "{probes:?}");
                    let results: Vec<_> = probes.iter().map(|&i| (i, Ok((i >= first_break).then(|| ("Q".to_string(), format!("{i}")))))).collect();
                    x.take(&results);
                    rounds += 1;
                    assert!(rounds < 10);
                }
                assert_eq!(x.hi as usize, first_break, "per {per}");
                if first_break < n {
                    assert_eq!(x.hit.as_ref().unwrap().1, format!("{first_break}"));
                } else {
                    assert_eq!(rounds, 1, "not broken at 1 kΩ: one round");
                }
                assert!(rounds <= if per == 1 { 5 } else { 4 }, "per {per} break {first_break}: {rounds} rounds");
            }
        }
    }

    /// The sample: a 100 V half bridge whose gates are held down by 10 kΩ, switched one after the other. A leak from the 100 V rail into the
    /// low gate of a few hundred kΩ breaks it (the next switching of the high side is a shoot-through); nothing without one.
    #[test]
    fn a_leak_into_the_low_gate_of_a_half_bridge_breaks_it_below_a_megohm() {
        let s: Schematic = serde_json::from_str(include_str!("../../../docs/examples/gate_leak.schjson")).unwrap();
        let c = crate::from_schematic(&s).unwrap();
        let r = leak_check(&s, &c, &LeakSettings { tran: TranSettings { tstop: 0.1, tstep: 50e-6, uic: false }, from: vec!["HV".into()], to: vec![] }).unwrap();
        assert!(r.baseline.is_empty(), "{:?}", r.baseline);
        let low = r.paths.iter().find(|p| p.part == "Q2").unwrap();
        let th = low.threshold.unwrap();
        assert!((100e3..=2.2e6).contains(&th), "{low:?}");
        assert!(low.finding.as_ref().unwrap().contains("°C"), "{low:?}");
        // the weakest spot comes first
        assert!(r.paths[0].threshold.unwrap() >= th, "{:?}", r.paths);
    }
}
