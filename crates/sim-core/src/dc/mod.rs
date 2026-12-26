//! DC operating point: modified nodal analysis + damped Newton-Raphson, with gmin and
//! source stepping as convergence aids.

use crate::circuit::{BjtModel, Circuit, DiodeModel, Element, MosModel, SwitchModel};
use crate::waveform::Waveform;
use std::fmt;

/// kT/q at the nominal 27 C (300.15 K): k/q = 8.617333e-5 V/K. (0.025852 was kT/q at 300.00 K, 0.05 %
/// low: a forward junction voltage is about 25 Vt, so that is 0.3 mV and a 1 % change of current.)
pub(crate) const VT: f64 = 8.617333262e-5 * 300.15;

#[derive(Clone, Debug, PartialEq)]
pub enum SimError {
    NoGround,
    /// The matrix cannot be solved: usually voltage sources in a loop / in parallel.
    Singular,
    NoConvergence,
    /// Bad analysis settings.
    Invalid(String),
}

impl fmt::Display for SimError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SimError::NoGround => write!(f, "GNDにつながる部品がありません"),
            SimError::Singular => write!(f, "回路方程式が解けません (電圧源のループや並列接続、コイルと電圧源のループなど)"),
            SimError::NoConvergence => write!(f, "収束しませんでした"),
            SimError::Invalid(m) => write!(f, "{m}"),
        }
    }
}

#[derive(Clone, Debug)]
pub struct ElementResult {
    pub name: String,
    /// Main current, flowing through the element from its first to its second terminal
    /// (resistor a->b, source p->n, diode a->k, transistor: collector current into C).
    pub current: f64,
    /// Voltage across the element, first minus second terminal (transistor: Vce).
    pub voltage: f64,
    /// Power absorbed (negative = delivered).
    pub power: f64,
    /// Further currents, e.g. transistor `Ib`, `Ie`.
    pub extra: Vec<(String, f64)>,
}

#[derive(Clone, Debug)]
pub struct DcResult {
    /// Voltage of every circuit node (ground included, 0 V).
    pub voltages: Vec<(String, f64)>,
    pub elements: Vec<ElementResult>,
    pub iterations: usize,
    pub strategy: &'static str,
    pub warnings: Vec<String>,
    /// The stored state (true = 1) of every flip-flop / latch / Schmitt trigger the answer was found with.
    pub seq_states: Vec<(String, bool)>,
    /// The solution vector, junction states and stored states the answer was found with: where `dc_op_from` starts the next solve.
    pub(crate) start: Start,
}

/// Where a solve of the same circuit with slightly different values can start: the last solution, its junction states and the stored
/// states of its flip-flops.
#[derive(Clone, Debug, Default)]
pub(crate) struct Start {
    pub x: Vec<f64>,
    pub vj: Vec<f64>,
    pub seq: Vec<f64>,
}

impl DcResult {
    pub fn voltage(&self, node: &str) -> Option<f64> {
        self.voltages.iter().find(|(n, _)| n == node).or_else(|| self.voltages.iter().find(|(n, _)| n.eq_ignore_ascii_case(node))).map(|(_, v)| *v)
    }
    pub fn element(&self, name: &str) -> Option<&ElementResult> {
        self.elements.iter().find(|e| e.name == name)
    }
}

// ------------------------------------------------------------------ compiled form

pub(crate) enum Ce {
    R { name: String, a: usize, b: usize, g: f64 },
    /// `held`: ideal voltage sources fix both ends (`held_nodes`), so its current changes nothing in the circuit and is C·dv/dt: taken with
    /// backward Euler, as the trapezoidal rule would keep the first instant's current alternating there for good.
    C { name: String, a: usize, b: usize, c: f64, idx: usize, held: bool },
    V { name: String, p: usize, n: usize, wave: Waveform, ac: Option<(f64, f64)>, br: usize },
    L { name: String, p: usize, n: usize, l: f64, br: usize, idx: usize, i0: f64, curve: Option<std::sync::Arc<crate::SatCurve>> },
    /// Mutual inductance `m` (H) between the inductors with branches `br1` / `br2` and history slots `idx1` / `idx2`.
    K { br1: usize, br2: usize, idx1: usize, idx2: usize, m: f64 },
    I { name: String, from: usize, to: usize, wave: Waveform, ac: Option<(f64, f64)> },
    E { name: String, p: usize, n: usize, cp: usize, cn: usize, gain: f64, br: usize },
    G { name: String, p: usize, n: usize, cp: usize, cn: usize, gm: f64 },
    D { name: String, a: usize, ai: usize, k: usize, rs: f64, is: f64, nvt: f64, vcrit: f64, bv: f64, ibv: f64, nbvt: f64, slot: usize, dm: DiodeModel, cap: Option<usize> },
    /// `bi` is the internal base node (equal to `b` when the model has no `rb`).
    Q { name: String, c: usize, b: usize, bi: usize, e: usize, ci: usize, ei: usize, m: BjtModel, slot: usize, cap: Option<usize> },
    M { name: String, d: usize, g: usize, s: usize, m: MosModel },
    S { name: String, a: usize, b: usize, cp: usize, cn: usize, m: SwitchModel },
    /// A flip-flop / latch / Schmitt trigger: two voltage-source outputs (`br_q`, `br_qb`; node 0 = unused) at the level of state `idx`.
    Seq { kind: crate::SeqKind, ins: Vec<usize>, q: usize, qb: usize, br_q: usize, br_qb: usize, idx: usize, lv: crate::SeqLevels },
    /// A digital cell (index into `Compiled::cells`): its outputs on analog nodes are sources behind `rout`.
    Cell { cell: usize },
    /// `br` is only meaningful for a voltage-type source.
    B { name: String, p: usize, n: usize, voltage: bool, br: usize, c: crate::expr::CExpr },
    /// Charge-type capacitor: `c` is Q(x); slots `idx` (voltage) and `idx + 1` (charge) of the capacitor state.
    Cq { name: String, a: usize, b: usize, c: crate::expr::CExpr, idx: usize },
}

/// (gmin, (step, trapezoidal) when dynamic)
type FactorKey = (u64, Option<(u64, bool)>, u64, u64);

pub(crate) struct Compiled {
    pub(crate) node_names: Vec<String>, // circuit nodes only
    pub(crate) n_caps: usize,
    pub(crate) n_inds: usize,
    n_nodes: usize,          // including ground and internal diode/base nodes
    pub(crate) n_unknowns: usize,
    n_slots: usize,
    /// No diode, transistor or switch: the equations are linear, so one solve is exact.
    linear: bool,
    /// Behavioural sources can make Newton cycle between two points (a clipped feedback loop),
    /// so the backtracking line search also rejects steps that do not reduce the residual.
    has_b: bool,
    /// Factorisations of the linear system keyed by (gmin, dynamic step); a few are kept because
    /// the step shrinks to land on source corners and then returns to the nominal value.
    cache: std::cell::RefCell<Vec<(FactorKey, std::rc::Rc<Factor>)>>,
    /// The pivot order and fill pattern of the last full factorisation (see `linalg::refactor`).
    plan: std::cell::RefCell<Option<std::rc::Rc<linalg::Symbolic>>>,
    /// The rows of the last matrix, handed back after its solve so that the next assembly fills the same buffers instead of
    /// allocating a row at a time (see `Mna::new`). Row `i` goes back to row `i`, so each keeps a capacity that fits it.
    rows_spare: std::cell::RefCell<Vec<Vec<(usize, f64)>>>,
    /// The same for the values of the last `linalg::refactor`.
    factor_spare: std::cell::RefCell<Vec<f64>>,
    /// Where the stamps of an assembly land (`mna::StampPlan`), and the stamp list of the last assembly, kept for its capacity.
    stamp_plan: std::cell::RefCell<Option<mna::StampPlan>>,
    log_spare: std::cell::RefCell<Vec<(u32, u32, f64)>>,
    /// Where `Strategy::Direct` starts instead of zero (`dc_op_from`): the answer of the same circuit with slightly different values.
    pub(crate) start: Option<(Vec<f64>, Vec<f64>)>,
    /// Where the last `Strategy::Gmin` of this `solve_op` gave up, for `Strategy::GminLong` to go on from (see `GminStall`).
    gmin_stall: std::cell::RefCell<Option<GminStall>>,
    pub(crate) ce: Vec<Ce>,
    /// The stored state (0 or 1) of every `Ce::Seq`, changed only between solves.
    pub(crate) seq_state: std::cell::RefCell<Vec<f64>>,
    /// The element name of every `Ce::Seq`, in the order of `seq_state`.
    pub(crate) seq_names: Vec<String>,
    /// The voltage every node (index `node - 1`) is pulled towards while gmin is large, and starts from: empty if the circuit has no `nodesets`.
    pub(crate) seed: Vec<f64>,
    /// Which entries of `seed` are guesses of the user (the others are 0 and must not be pulled).
    pub(crate) seeded: Vec<bool>,
    /// The digital cells and the state they keep outside the circuit equations (`digital.rs`).
    pub(crate) cells: Vec<DCell>,
    pub(crate) dnets: DigNets,
    pub(crate) dstat: DigStatic,
    pub(crate) dig: std::cell::RefCell<Dig>,
    /// The `nodesets` that name a digital net: (node, volts).
    pub(crate) dig_seeds: Vec<(usize, f64)>,
}


mod build;
mod devices;
mod digital;
mod linalg;
mod mna;
mod newton;
mod seq;

// the pieces see each other through the parent; the rest of the crate gets what it needs from here
use build::*;
use devices::*;
use digital::*;
use linalg::*;

pub(crate) use build::{compile, v};
pub(crate) use devices::{bjt_eval, bjt_qbc, bjt_qbe, bjt_qbe_dvbc, diode_q, diode_recomb, exp_safe, mos_eval};
#[cfg(test)]
pub(crate) use devices::depletion;
pub(crate) use mna::{Ctx, Dyn};
pub(crate) use newton::{Attempt, Fail};
#[cfg(test)]
pub(crate) use newton::REFAC;

// ------------------------------------------------------------------ public entry

/// Nodes without a DC path to ground (capacitors are open; ideal current sources and
/// controlled-source inputs do not provide one).
fn floating_nodes(c: &Circuit) -> Vec<usize> {
    let n = c.names.len();
    let mut parent: Vec<usize> = (0..n).collect();
    fn find(p: &mut [usize], i: usize) -> usize {
        let mut r = i;
        while p[r] != r {
            r = p[r];
        }
        let mut c = i;
        while p[c] != r {
            let nx = p[c];
            p[c] = r;
            c = nx;
        }
        r
    }
    let mut union = |a: usize, b: usize| {
        let (ra, rb) = (find(&mut parent, a), find(&mut parent, b));
        parent[ra] = rb;
    };
    for e in &c.elements {
        match e {
            Element::Resistor { a, b, .. } | Element::Inductor { a, b, .. } => union(*a, *b),
            Element::VSource { p, n, .. } | Element::Vcvs { p, n, .. } => union(*p, *n),
            Element::Diode { a, k, .. } => union(*a, *k),
            Element::Mosfet { d, s, .. } => union(*d, *s),
            Element::Switch { a, b, .. } => union(*a, *b),
            Element::Mutual { .. } => {}
            // the outputs are voltage sources against ground
            Element::Seq { q, qb, .. } => {
                union(*q, 0);
                union(*qb, 0);
            }
            // outputs are sources against ground; an input left to the cells reads as low, so it is not a floating node
            Element::Cell { ins, out, outb, .. } => {
                ins.iter().chain([out, outb]).for_each(|n| union(*n, 0));
            }
            Element::Bjt { c, b, e, .. } => {
                union(*c, *e);
                union(*b, *e);
            }
            Element::BSource { p, n, voltage: true, .. } => union(*p, *n),
            Element::Capacitor { .. } | Element::ChargeCap { .. } | Element::ISource { .. } | Element::Vccs { .. } | Element::BSource { .. } => {}
        }
    }
    let g = find(&mut parent, 0);
    (1..n).filter(|&i| find(&mut parent, i) != g).collect()
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Strategy {
    Direct,
    /// Gmin stepping that gives up on a decade it cannot split small enough.
    Gmin,
    /// `Gmin`, which then goes on with forty times the iteration limit (a circuit that only crawls to its solution). Tried after the
    /// others: when it fails it takes a second or more, and the others usually settle the circuits it fails on in a few dozen ms.
    GminLong,
    Source,
    /// Switches start with wide transitions that narrow step by step to the modelled width
    /// (latches and comparators built from switches have no usable gradient otherwise).
    Widen,
}

/// The order in which the operating point is attempted before an AC or noise run (a transient uses `TRAN_START_ORDER`). Those
/// rely on a bistable or oscillating circuit reporting "no operating point" and starting from zero.
pub(crate) const DC_ORDER: [Strategy; 4] = [Strategy::Direct, Strategy::Gmin, Strategy::Source, Strategy::GminLong];

/// The start of a transient run: `DC_ORDER` without `GminLong`. A transient that finds no operating point starts from zero, and over
/// the tests the long iteration was only ever reached at the start of oscillators, where it never converged and took four tries of
/// 6000 iterations (0.29 s of the combined demo's 0.58 s). A circuit that only crawls to its operating point (a vendor gate driver
/// built from saturating sources) now settles there from zero in the first part of the run instead.
pub(crate) const TRAN_START_ORDER: [Strategy; 3] = [Strategy::Direct, Strategy::Gmin, Strategy::Source];

/// `dc_op` (the DC panel) also tries `Widen`, so that a latch settles into one of its stable states. It comes right after `Direct`: it
/// solved all 67 bundled examples in 0.22 s where gmin stepping took 0.7 s (and failed two), with the same answers
/// (`tests_bench::bench_dc_strategies_all`). `DC_ORDER` (a transient, AC or noise run) has no `Widen`: an oscillator or latch must be
/// allowed to report "no operating point" there.
pub(crate) const DC_ORDER_WIDEN: [Strategy; 5] = [Strategy::Direct, Strategy::Widen, Strategy::Gmin, Strategy::Source, Strategy::GminLong];

/// A circuit with more unknowns than this gives up switch widening as soon as the plain Newton steps fail at its first stage.
const WIDEN_QUICK_GIVE_UP: usize = 300;

/// The state gmin stepping had reached when its stage failed: the solution at gmin = 10^-`e`, its iterations so far, and the size `de`
/// (in decades) of the stage that failed. `Strategy::GminLong` takes up from here with its long iteration instead of walking the
/// same stages again (which repeated every failed damped try: 0.15 s of the combined demo's 0.6 s start).
struct GminStall {
    x: Vec<f64>,
    vj: Vec<f64>,
    iters: usize,
    e: f64,
    de: f64,
}

/// The gmin (in decades below 1 S) of the first stage of gmin stepping, then the larger ones it falls back on. The usual 1e-2
/// holds every circuit that solved before. A model built from current sources with stiff clamps (Microchip's TC4421: a 1 A
/// source into a node held by tables of 10 A per mV that go flat after 1 mV) sends the node a hundred volts past its clamp at
/// 1e-2, where the table no longer pulls back, and Newton jumps between the two clamps for good. At 1e-1 the overshoot is a
/// few volts, the first stage settles in 4 iterations and the stages down to 1e-12 follow (`docs/code-notes/sim-core/performance.md`).
const GMIN_FIRST_STAGES: [f64; 3] = [2.0, 1.0, 0.0];

impl Compiled {
    /// The first stage of gmin stepping from `x0`: `newton` at 1e-2; when that does not converge, one plain Newton pass at each
    /// larger gmin of `GMIN_FIRST_STAGES`, and only then the damped retries at 1e-2. A circuit that a larger gmin settles does
    /// so in a few iterations; one it does not (an oscillator: the combined demo with its board wiring) pays for the damped
    /// retries once. With `nodeset`s only 1e-2, the strength the seeds are held with. Returns the solution and its stage.
    fn gmin_first_stage(&self, x0: Vec<f64>, vj0: Vec<f64>, hold: &dyn Fn(f64) -> Ctx<'static>) -> Result<(Attempt, f64), Fail> {
        let first = GMIN_FIRST_STAGES[0];
        match self.newton(x0.clone(), vj0.clone(), &hold(10f64.powf(-first))) {
            Ok(a) => return Ok((a, first)),
            // a singular circuit is singular at every gmin
            Err(Fail::Singular) => return Err(Fail::Singular),
            Err(Fail::NoConv) => {}
        }
        if self.seed.is_empty() {
            for &e in &GMIN_FIRST_STAGES[1..] {
                match self.newton_with(x0.clone(), vj0.clone(), &hold(10f64.powf(-e)), false, 1.0, f64::INFINITY) {
                    Ok(a) => return Ok((a, e)),
                    Err(Fail::Singular) => return Err(Fail::Singular),
                    Err(Fail::NoConv) => {}
                }
            }
        }
        let a = self.damped_retries(x0, vj0, &hold(10f64.powf(-first)))?;
        Ok((a, first))
    }

    fn run(&self, which: Strategy) -> Result<Attempt, Fail> {
        let mut zero_x = vec![0.0; self.n_unknowns];
        if !self.seed.is_empty() {
            zero_x[..self.seed.len()].copy_from_slice(&self.seed);
        }
        let zero_vj = vec![0.0; self.n_slots];
        match which {
            // one short plain pass and the line search: a circuit these do not settle goes to gmin stepping (the damped passes of
            // `newton` and the full 150 plain iterations only made its failure four times as long, see `newton::DC_PLAIN_CAP`)
            Strategy::Direct => {
                let ctx = Ctx::dc(crate::options::options().gmin, 1.0);
                let (zero_x, zero_vj) = self.start.clone().unwrap_or((zero_x, zero_vj));
                match self.newton_plain_capped(zero_x.clone(), zero_vj.clone(), &ctx, newton::DC_PLAIN_CAP) {
                    Err(Fail::NoConv) => self.newton_with(zero_x, zero_vj, &ctx, true, 1.0, f64::INFINITY),
                    other => other,
                }
            }
            Strategy::Gmin | Strategy::GminLong => {
                // gmin from 1e-2 (or a larger first stage, `GMIN_FIRST_STAGES`) down to 1e-12 (a decade at a time), each step starting from the previous solution. A step
                // that does not converge is split into smaller ones: a latch or a current-limited output stage can need
                // hundreds of iterations for a decade, but only a few for a third of it.
                // with `nodeset`s the pull to the seeds stays at the strength of the first stage while gmin falls (like SPICE: the seeds
                // decide which state a latch is in), and is released at the end
                let hold = |gmin: f64| {
                    let mut c = Ctx::dc(gmin, 1.0);
                    if !self.seed.is_empty() {
                        c.seed_g = Some(1e-2);
                    }
                    c
                };
                // the long variant goes on from where the plain one gave up in this `solve_op`, straight to its long iteration
                let stall = if which == Strategy::GminLong { self.gmin_stall.borrow_mut().take() } else { None };
                *self.gmin_stall.borrow_mut() = None;
                let resumed = stall.is_some();
                let (mut x, mut vj, mut iters, mut e, mut de) = match stall {
                    Some(st) => (st.x, st.vj, st.iters, st.e, st.de),
                    None => {
                        let (first, e) = self.gmin_first_stage(zero_x, zero_vj, &hold)?;
                        (first.x, first.vj, first.iterations, e, 1.0f64)
                    }
                };
                let mut skip_short = resumed;
                // the stage sizes that only had `newton` from the present point and failed (see below)
                let mut plain_only: Vec<f64> = vec![];
                while e < 12.0 - 1e-9 {
                    let target = (e + de).min(12.0);
                    let ctx = hold(10f64.powf(-target));
                    // a stage that fails is split, so the damped retries (a latch close to its split point) are first tried on the
                    // smallest one only, before the stepping gives up
                    let short = if std::mem::take(&mut skip_short) {
                        Err(Fail::NoConv)
                    } else if de >= 1.0 / 8.0 {
                        self.newton(x.clone(), vj.clone(), &ctx)
                    } else {
                        self.newton_damped(x.clone(), vj.clone(), &ctx)
                    };
                    match short {
                        Ok(a) => {
                            iters += a.iterations;
                            x = a.x;
                            vj = a.vj;
                            de = (de * 2.0).min(1.0);
                            e = target;
                            plain_only.clear();
                        }
                        Err(_) if de >= 1.0 / 8.0 => {
                            plain_only.push(de);
                            de /= 2.0;
                        }
                        // already a small step. First the damped retries for the larger stages from this point that only had
                        // `newton` (smallest first): a damped iteration can slide into the solution of a larger step that the
                        // smaller ones do not reach (Microchip's TC4421 with its input high: 1e-1.625 to 1e-1.875 only)
                        Err(f) => {
                            let rescued = plain_only.iter().rev().find_map(|&d| {
                                let t = (e + d).min(12.0);
                                self.damped_retries(x.clone(), vj.clone(), &hold(10f64.powf(-t))).ok().map(|a| (a, d, t))
                            });
                            plain_only.clear();
                            if let Some((a, d, t)) = rescued {
                                iters += a.iterations;
                                x = a.x;
                                vj = a.vj;
                                de = (d * 2.0).min(1.0);
                                e = t;
                                continue;
                            }
                            // a circuit with saturating gates (current-limited output stages, latches built from them) can crawl
                            // towards the solution for hundreds of iterations: the long variant gives it forty times as many
                            if which == Strategy::Gmin {
                                if matches!(f, Fail::NoConv) {
                                    *self.gmin_stall.borrow_mut() = Some(GminStall { x, vj, iters, e, de });
                                }
                                return Err(f);
                            }
                            let a = self.newton_long(x.clone(), vj.clone(), &ctx).map_err(|_| f)?;
                            // a "solution" with a node at a million volts is a runaway that only looks converged (relative tolerances)
                            if a.x.iter().take(self.n_nodes - 1).any(|v| v.abs() > 1e6) {
                                return Err(Fail::NoConv);
                            }
                            iters += a.iterations;
                            x = a.x;
                            vj = a.vj;
                            e = target;
                        }
                    }
                }
                if !self.seed.is_empty() {
                    let ctx = Ctx::dc(1e-12, 1.0);
                    let a = self.newton_damped(x.clone(), vj.clone(), &ctx).or_else(|f| self.newton_long(x, vj, &ctx).map_err(|_| f))?;
                    iters += a.iterations;
                    x = a.x;
                    vj = a.vj;
                }
                Ok(Attempt { x, vj, iterations: iters })
            }
            Strategy::Source => {
                // ramp every independent source from 0 to full value
                let (mut x, mut vj, mut iters) = (zero_x, zero_vj, 0);
                for step in 1..=25 {
                    let a = self.newton(x, vj, &Ctx::dc(crate::options::options().gmin, step as f64 / 25.0))?;
                    iters += a.iterations;
                    x = a.x;
                    vj = a.vj;
                }
                Ok(Attempt { x, vj, iterations: iters })
            }
            Strategy::Widen => {
                let (mut x, mut vj, mut iters) = (zero_x, zero_vj, 0);
                for (k, widen) in [1000.0, 300.0, 100.0, 30.0, 10.0, 5.0, 3.0, 2.0, 1.5, 1.0].into_iter().enumerate() {
                    let ctx = Ctx { sw_widen: widen, ..Ctx::dc(crate::options::options().gmin, 1.0) };
                    // the first stage is the easy one (the switches are at their softest): on a big circuit, when even the plain Newton
                    // steps do not land there, the damped variants (a dozen more tries, seconds for hundreds of unknowns) rarely do, so
                    // the next strategy gets its turn. Small circuits keep them (two bundled chargers need them, and they cost nothing).
                    let a = if k == 0 && self.n_unknowns > WIDEN_QUICK_GIVE_UP { self.newton(x, vj, &ctx)? } else { self.newton_damped(x, vj, &ctx)? };
                    iters += a.iterations;
                    x = a.x;
                    vj = a.vj;
                }
                Ok(Attempt { x, vj, iterations: iters })
            }
        }
    }
}

pub fn dc_op(circuit: &Circuit) -> Result<DcResult, SimError> {
    let mut r = dc_op_with(circuit, &DC_ORDER_WIDEN)?;
    r.warnings.extend(moving_source_warning(circuit));
    Ok(r)
}

/// Floating-node warnings are produced by the caller; this only needs a ground reference.
pub(crate) fn has_ground(circuit: &Circuit) -> bool {
    circuit.elements.iter().any(|e| match e {
        Element::Resistor { a, b, .. } | Element::Capacitor { a, b, .. } | Element::ChargeCap { a, b, .. } | Element::Inductor { a, b, .. } => *a == 0 || *b == 0,
        Element::VSource { p, n, .. } => *p == 0 || *n == 0,
        Element::ISource { from, to, .. } => *from == 0 || *to == 0,
        Element::Diode { a, k, .. } => *a == 0 || *k == 0,
        Element::Mosfet { d, g, s, .. } => *d == 0 || *g == 0 || *s == 0,
        Element::Switch { a, b, cp, cn, .. } => *a == 0 || *b == 0 || *cp == 0 || *cn == 0,
        Element::Mutual { .. } => false,
        Element::Seq { .. } | Element::Cell { .. } => true,
        Element::Bjt { c, b, e, .. } => *c == 0 || *b == 0 || *e == 0,
        Element::Vcvs { p, n, .. } | Element::Vccs { p, n, .. } | Element::BSource { p, n, .. } => *p == 0 || *n == 0,
    })
}

/// The line for a DC answer of a circuit with a source that moves with time (pulse, sine ...): the operating point is the circuit at
/// time 0, not where it settles. Only `dc_op` adds it: a transient run starts from that point on purpose.
fn moving_source_warning(circuit: &Circuit) -> Option<String> {
    let moving: Vec<&str> = circuit
        .elements
        .iter()
        .filter_map(|e| match e {
            Element::VSource { name, wave, .. } if !matches!(wave, crate::waveform::Waveform::Dc(_)) => Some(name.as_str()),
            _ => None,
        })
        .collect();
    if moving.is_empty() {
        return None;
    }
    // the sources of the circuit are named; one inside a part (a name with a dot: the clock of a converter model) is only counted
    let mine: Vec<&str> = moving.iter().filter(|n| !n.contains('.')).take(3).copied().collect();
    let inside = moving.iter().filter(|n| n.contains('.')).count();
    let mut who = mine.join("・");
    if inside > 0 {
        who.push_str(if who.is_empty() { "部品の中の電源" } else { " と部品の中の電源" });
    }
    Some(format!(
        "時間で変わる電源 ({who}) があります。DC 解析は時間 0 の状態で計算するので、スイッチングやパルスで動く回路は、落ち着いた出力になりません。時間を追って確かめるには「過渡解析」を使ってください"
    ))
}

pub(crate) fn floating_warnings(circuit: &Circuit) -> Vec<String> {
    let mut w = circuit.warnings.clone();
    // a net that only a part's pin outside its model is on (an NC pin, the 4N35's base) touches nothing: nothing to say
    let mut touched = vec![false; circuit.names.len()];
    for e in &circuit.elements {
        for n in e.nodes() {
            if let Some(t) = touched.get_mut(n) {
                *t = true;
            }
        }
    }
    for i in floating_nodes(circuit) {
        // a node inside a part ("U1.comp", "C1.esr") is the model's business: the learner cannot wire it
        if circuit.names[i].contains('.') || !touched[i] {
            continue;
        }
        w.push(format!("ノード {} にGNDへのDC経路がありません (0Vとして扱います)", circuit.names[i]));
    }
    w
}

/// The operating point a small-signal run (AC, noise) linearises around. The usual order first; when it finds none, switch widening as
/// the DC panel does (a sheet with a latch or a 555 next to the analog part had no AC at all while its DC panel worked). The note
/// says so, because a latch was set into one of its states and an oscillator was held still, so that part of the answer is a guide.
pub(crate) fn small_signal_op(cm: &Compiled) -> Result<(Attempt, Option<String>), SimError> {
    match solve_op(cm, &DC_ORDER) {
        Err(SimError::NoConvergence) => {
            let (op, _) = solve_op(cm, &[Strategy::Widen])?;
            Ok((op, Some("動作点がふつうの方法では求まらなかったので、スイッチ (ロジック・比較器・ラッチ) の切り替わりをなだらかにして求めました。ラッチは安定な状態の1つに、発振する部分は止まった状態にして計算しているので、その部分の結果は目安です".to_string())))
        }
        other => other.map(|(op, _)| (op, None)),
    }
}

/// The error for a net name that is not in the circuit, with the names that are (a typo, or "N$2" lost by the shell, then shows what
/// to type instead of a bare "ノード N が見つかりません").
pub(crate) fn no_such_net(c: &Circuit, name: &str) -> SimError {
    let some: Vec<&str> = c.names.iter().map(String::as_str).filter(|n| !n.contains('.') && *n != "0").take(30).collect();
    SimError::Invalid(format!("「{}」という名前のネットがありません (ネット: {})", name.trim(), some.join(", ")))
}

/// Try the strategies in order; the first that converges wins.
pub(crate) fn solve_op(cm: &Compiled, order: &[Strategy]) -> Result<(Attempt, &'static str), SimError> {
    TROUBLE.with(|t| t.borrow_mut().take());
    cm.gmin_stall.borrow_mut().take();
    newton::LIMITED_USED.with(|c| c.set(false));
    newton::STUCK.with(|s| s.set(None));
    let mut last = SimError::NoConvergence;
    // The guesses of the user (`nodeset`) are only honoured by gmin stepping, which pulls the nodes to them: a latch settles into the state
    // that was asked for. Switch widening ignores them, so with guesses it keeps its old place after source stepping.
    let mut order = order.to_vec();
    if !cm.seed.is_empty()
        && let Some(w) = order.iter().position(|s| *s == Strategy::Widen)
    {
        order.remove(w);
        let after = order.iter().position(|s| *s == Strategy::Source).map_or(order.len(), |i| i + 1);
        order.insert(after, Strategy::Widen);
    }
    for &which in &order {
        // a circuit with `nodesets` is solved with gmin stepping (which pulls the nodes to the seeds): a direct solve would ignore them
        if !cm.seed.is_empty() && matches!(which, Strategy::Direct) {
            continue;
        }
        match cm.run(which) {
            Ok(mut att) => {
                // the stored states of flip-flops and latches follow the operating point: update them and solve again until
                // they agree with the voltages (a few rounds at most; a ring of them can chase its own tail)
                if cm.has_seq() {
                    for _ in 0..16 {
                        if !cm.seq_update(None, &att.x) {
                            break;
                        }
                        match cm.run(which) {
                            Ok(a) => att = a,
                            Err(_) => break,
                        }
                    }
                }
                // digital cells: settle them on the solution, and solve again while their outputs or supplies move the answer
                if cm.has_cells() {
                    for _ in 0..16 {
                        let (resolve, _) = cm.dig_update(&att.x, None);
                        if !resolve {
                            break;
                        }
                        match cm.run(which) {
                            Ok(a) => att = a,
                            Err(_) => break,
                        }
                    }
                    cm.fix_nodes(&mut att.x);
                }
                let name = match which {
                    Strategy::Direct => "direct",
                    Strategy::Gmin | Strategy::GminLong => "gmin stepping",
                    Strategy::Source => "source stepping",
                    Strategy::Widen => "switch widening",
                };
                return Ok((att, name));
            }
            // a circuit that is singular for good fails every strategy at its first iteration, which costs nothing
            Err(Fail::Singular) => last = SimError::Singular,
            Err(Fail::NoConv) => last = SimError::NoConvergence,
        }
    }
    if last == SimError::NoConvergence
        && let Some((i, before, after)) = newton::STUCK.with(|s| s.get())
        && let Some(name) = cm.node_names.get(i + 1)
    {
        TROUBLE.with(|t| *t.borrow_mut() = Some(trouble_text(name, before, after)));
    }
    Err(last)
}

thread_local! {
    static TROUBLE: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
}

fn trouble_text(node: &str, before: f64, after: f64) -> String {
    let place = match node.split_once('.') {
        Some((part, _)) => format!("部品 {part} の中のノード {node}"),
        None => format!("ノード {node}"),
    };
    if after.abs() > 1e3 {
        // a node at kilovolts is the iteration running away, not a place that is merely hard to settle: it need not be the cause
        format!(
            "計算が発散しました。最後の繰り返しで一番大きく動いたのは {place} です ({before:.4} V から {after:.4} V)。ここは暴走の結果で、原因とは限りません。非線形な部品 (比較器・基準電圧・オペアンプのマクロモデルなど) が複数つながっていると、ゼロからの計算が飛び出すことがあります。部品を1つずつ外して、収束するようになるものを探すと、組み合わせの原因が分かります"
        )
    } else {
        format!(
            "計算の最後まで落ち着かなかったのは {place} です (最後の繰り返しで {before:.4} V から {after:.4} V へ動きました)。この近くの部品の向き・値と、帰還のかかり方を見直してください。2つの状態を持つ部品 (ヒステリシスつきの比較器など) や、電圧に応じて電流が決まる部品が近くにあると、DCでは答えが1点に決まらないことがあります"
        )
    }
}

/// Where the last DC solve that gave up was still unsettled (None if the last solve succeeded or has no such place).
pub fn last_convergence_trouble() -> Option<String> {
    TROUBLE.with(|t| t.borrow().clone())
}

/// `dc_op` of a circuit that differs from the one `prev` was solved for only in its values (the same elements and nodes): the solve
/// starts from `prev`'s answer and stored states, which takes a few Newton steps where a solve from zero may need gmin or source
/// stepping. When that start does not converge, the usual strategies follow from zero.
pub fn dc_op_from(circuit: &Circuit, prev: &DcResult) -> Result<DcResult, SimError> {
    let mut r = dc_op_inner(circuit, &DC_ORDER_WIDEN, Some(&prev.start))?;
    r.warnings.extend(moving_source_warning(circuit));
    Ok(r)
}

pub(crate) fn dc_op_with(circuit: &Circuit, order: &[Strategy]) -> Result<DcResult, SimError> {
    dc_op_inner(circuit, order, None)
}

fn dc_op_inner(circuit: &Circuit, order: &[Strategy], start: Option<&Start>) -> Result<DcResult, SimError> {
    if !has_ground(circuit) {
        return Err(SimError::NoGround);
    }
    let mut warnings = floating_warnings(circuit);
    let mut cm = compile(circuit);
    if let Some(s) = start
        && s.x.len() == cm.n_unknowns
        && s.vj.len() == cm.n_slots
        && s.seq.len() == cm.seq_state.borrow().len()
    {
        cm.start = Some((s.x.clone(), s.vj.clone()));
        *cm.seq_state.borrow_mut() = s.seq.clone();
    }
    let (att, name) = solve_op(&cm, order)?;
    if newton::LIMITED_USED.with(|c| c.get()) {
        warnings.push("この答えは、ふつうの方法では収束せず、1回の変化を小さくした特別な反復で求めました。2つの状態を持つ回路 (555 の点滅・フリップフロップ・ヒステリシスつきの比較器) や発振回路では、実際には落ち着かない点が出ることがあります。時間を追って確かめるには「過渡解析」を使ってください".to_string());
    }
    Ok(report(&cm, &att, name, warnings))
}

fn report(cm: &Compiled, att: &Attempt, strategy: &'static str, mut warnings: Vec<String>) -> DcResult {
    let x = &att.x;
    let els = cm.element_results(x, None, &vec![0.0; cm.n_caps]);
    let voltages = cm.node_names.iter().enumerate().map(|(i, n)| (n.clone(), v(x, i))).collect();
    let mut seq_states: Vec<(String, bool)> = cm.seq_names.iter().cloned().zip(cm.seq_state.borrow().iter().map(|s| *s > 0.5)).collect();
    seq_states.extend(cm.cell_states());
    warnings.extend(cm.bus_warnings());
    if !seq_states.is_empty() {
        let ones = seq_states.iter().filter(|(_, s)| *s).count();
        warnings.push(format!(
            "この回路には記憶素子 (フリップフロップ・ラッチ・シュミットトリガ) が {} 個あります。DC の答えは、記憶の初期値 (既定はすべて 0) から求めた一つの状態で ({} 個が 1)、電源を入れたときの状態は決まっていません",
            seq_states.len(),
            ones
        ));
    }
    let start = Start { x: att.x.clone(), vj: att.vj.clone(), seq: cm.seq_state.borrow().clone() };
    DcResult { voltages, elements: els, iterations: att.iterations, strategy, warnings, seq_states, start }
}

impl Compiled {
    /// Drops the kept factorisations of the linear system (an element's value has been changed in place).
    pub(crate) fn forget_factors(&self) {
        self.cache.borrow_mut().clear();
    }

    pub(crate) fn zero_junction_state(&self) -> Vec<f64> {
        vec![0.0; self.n_slots]
    }

    /// Currents, voltages and powers at solution `x`. `t` selects the source values
    /// (`None` = DC); `cap_i` are the capacitor currents (zero at DC).
    pub(crate) fn element_results(&self, x: &[f64], t: Option<f64>, cap_i: &[f64]) -> Vec<ElementResult> {
        let mut els = vec![];
        self.visit_elements(x, t, cap_i, |name, current, voltage, extra, power| {
            els.push(ElementResult { name: name.to_string(), current, voltage, power, extra });
        });
        els
    }

    /// Calls `push(name, current, voltage, extra, power)` for every element, in circuit order.
    pub(crate) fn visit_elements(&self, x: &[f64], t: Option<f64>, cap_i: &[f64], mut push: impl FnMut(&str, f64, f64, Vec<(String, f64)>, f64)) {
        let src = |w: &Waveform| match t {
            Some(t) => w.eval(t),
            None => w.dc_value(),
        };
        for e in &self.ce {
            match e {
                Ce::R { name, a, b, g } => {
                    let vv = v(x, *a) - v(x, *b);
                    push(name, vv * g, vv, vec![], vv * vv * g);
                }
                Ce::C { name, a, b, idx, .. } | Ce::Cq { name, a, b, idx, .. } => {
                    let (vv, i) = (v(x, *a) - v(x, *b), cap_i[*idx]);
                    push(name, i, vv, vec![], vv * i);
                }
                Ce::V { name, p, n, br, .. } | Ce::L { name, p, n, br, .. } | Ce::E { name, p, n, br, .. } => {
                    let (i, vv) = (x[*br], v(x, *p) - v(x, *n));
                    push(name, i, vv, vec![], vv * i);
                }
                Ce::K { .. } | Ce::Seq { .. } | Ce::Cell { .. } => {}
                Ce::I { name, from, to, wave, .. } => {
                    let (i, vv) = (src(wave), v(x, *from) - v(x, *to));
                    push(name, i, vv, vec![], vv * i);
                }
                Ce::G { name, p, n, cp, cn, gm } => {
                    let (i, vv) = (gm * (v(x, *cp) - v(x, *cn)), v(x, *p) - v(x, *n));
                    push(name, i, vv, vec![], vv * i);
                }
                Ce::D { name, a, ai, k, rs, is, nvt, bv, ibv, nbvt, dm, .. } => {
                    let vd = v(x, *ai) - v(x, *k);
                    let mut id = is * (exp_safe(vd / nvt) - 1.0) + diode_recomb(dm, vd).0;
                    if bv.is_finite() {
                        id -= ibv * exp_safe(-(vd + bv) / nbvt);
                    }
                    let i = if *rs > 0.0 { (v(x, *a) - v(x, *ai)) / rs } else { id };
                    let vv = v(x, *a) - v(x, *k);
                    push(name, i, vv, vec![], vv * i);
                }
                Ce::M { name, d, g, s, m } => {
                    let pol = if m.pmos { -1.0 } else { 1.0 };
                    let (vgs, vds) = (v(x, *g) - v(x, *s), v(x, *d) - v(x, *s));
                    let id = pol * mos_eval(m, pol * vgs, pol * vds).0;
                    push(name, id, vds, vec![("Vgs".into(), vgs)], vds * id);
                }
                Ce::S { name, a, b, cp, cn, m, .. } => {
                    let (vab, vc) = (v(x, *a) - v(x, *b), v(x, *cp) - v(x, *cn));
                    let i = m.eval(vc).0 * vab;
                    push(name, i, vab, vec![("Vc".into(), vc)], vab * i);
                }
                Ce::B { name, p, n, voltage, br, c } => {
                    let vv = v(x, *p) - v(x, *n);
                    let i = if *voltage { x[*br] } else { c.eval(x, t.unwrap_or(0.0)).0 };
                    push(name, i, vv, vec![], vv * i);
                }
                Ce::Q { name, c, b, bi, e, ci, ei, m, .. } => {
                    let pol = if m.pnp { -1.0 } else { 1.0 };
                    let q = bjt_eval(m, pol * (v(x, *bi) - v(x, *ei)), pol * (v(x, *bi) - v(x, *ci)));
                    let (ic, ib, ie) = (pol * q.ic, pol * q.ib, pol * q.ie);
                    let p = v(x, *c) * ic + v(x, *b) * ib + v(x, *e) * ie;
                    push(name, ic, v(x, *c) - v(x, *e), vec![("Ib".into(), ib), ("Ie".into(), ie)], p);
                }
            }
        }
    }
}
