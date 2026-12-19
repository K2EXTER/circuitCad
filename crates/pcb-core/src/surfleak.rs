//! Surface leakage over a dirty board: how much current the copper at high voltage pushes over the surface (dust, moisture, salt,
//! insects make it a weak resistive film) into a transistor's gate or base, and how dirty the board has to get before that current
//! turns the transistor on. The circuit side (`sim_core::leakage`) gives the leak current that breaks each gate (`Victim::breaks_at`);
//! here the board's own copper decides how much leaks.
//!
//! The surface is a sheet of resistance ρs (Ω/□) on the outer layers. Around each gate's copper (`MARGIN` mm) it is cut into square
//! cells: copper cells hold their net's voltage (the highest the net reaches in the circuit's run, `LeakInput::volts`; nets not listed,
//! like GND, are at 0 V and take the leak away: a guard), the gate's copper is at 0 V, and the bare cells between are solved for
//! (Laplace's equation on the sheet, conjugate gradients). Between two neighbouring square cells the conductance is 1/ρs whatever their
//! size, so the current into the gate is `current_at_1 / ρs`. Nets the gate's drive feeds through a resistor (`Victim::floating`: the
//! driver's side of the gate resistor, high-impedance while it is off) are not guards: their copper is one conductor at a voltage of
//! its own, so a leak onto them reaches the gate as well. Holes, slots and the outside of the board carry nothing.
//!
//! The share of each high-voltage net follows from one more solve with the gate at 1 V and every other copper at 0 V (the current
//! into a net's copper there is its conductance to the gate: reciprocity), and where the forward solve's current enters the gate's
//! copper is the place to look at. The gate breaks once ρs < `rho_break` = current_at_1 / breaks_at; `DIRT_LEVELS` say what dirt
//! that is. Both outer faces leak side by side (a through-hole pad is on both).

use crate::drc::geo::{dist, shape_geo, Geo};
use crate::geom::inside_polygon;
use crate::model::*;

/// How far round the gate's copper the surface is solved (mm): a leak from farther away is negligible beside the near copper.
pub const MARGIN: f64 = 6.0;
/// The most cells of one gate's region (the cell grows above `MIN_CELL` to stay under it).
const MAX_CELLS: f64 = 30_000.0;
const MIN_CELL: f64 = 0.05;

/// Rough surface resistances of a board's surface (Ω/□), cleanest first, with what makes them: the scale the answer is read on.
/// Orders of magnitude only: a real board's depends on the solder resist, the flux left, the dust, the humidity and the salt.
pub const DIRT_LEVELS: [(f64, &str, &str); 4] = [
    (1e12, "きれい", "新しい基板・乾いた空気"),
    (1e10, "ほこり・湿気", "屋内で数年・梅雨の湿気"),
    (1e8, "汚れ・結露", "室外機・台所・結露する所"),
    (1e6, "水の膜・塩分・虫", "海の近く・水滴・虫の死骸やふん"),
];

/// The gate (or base) a leak goes into.
#[derive(Clone, Debug)]
pub struct Victim {
    pub net: String,
    /// The transistor it belongs to.
    pub part: String,
    /// The leak current that breaks the circuit (A): the threshold the circuit's leak check found, as a current.
    pub breaks_at: f64,
    /// Nets that are not guards: the driver's side of the gate resistor, high-impedance while it is off.
    pub floating: Vec<String>,
    /// Each net's largest voltage from this transistor's source or emitter (V); empty: `LeakInput::volts`. A high side's gate rides on
    /// its source, so the source's own copper pushes nothing into it.
    pub volts: Vec<(String, f64)>,
}

#[derive(Clone, Debug, Default)]
pub struct LeakInput {
    /// Each net's highest voltage in the run (V); a net not listed is at 0 V.
    pub volts: Vec<(String, f64)>,
    pub victims: Vec<Victim>,
}

impl LeakInput {
    /// From the circuit's leak check: the net voltages, the pairs that broke as (gate net, transistor, leak current that broke it),
    /// and each gate's drive nets. A gate broken from several nets keeps the smallest current (the leak current that turns it on
    /// hardly depends on where it comes from).
    pub fn from_check(
        volts: Vec<(String, f64)>,
        broken: impl IntoIterator<Item = (String, String, f64)>,
        drive: &[(String, Vec<String>)],
        gate_volts: &[(String, Vec<(String, f64)>)],
    ) -> LeakInput {
        let mut victims: Vec<Victim> = vec![];
        for (net, part, amps) in broken {
            if !(amps > 0.0) {
                continue;
            }
            match victims.iter_mut().find(|v| v.net.eq_ignore_ascii_case(&net)) {
                Some(v) => v.breaks_at = v.breaks_at.min(amps),
                None => {
                    let floating = drive.iter().find(|(g, _)| g.eq_ignore_ascii_case(&net)).map(|d| d.1.clone()).unwrap_or_default();
                    let own = gate_volts.iter().find(|(g, _)| g.eq_ignore_ascii_case(&net)).map(|d| d.1.clone()).unwrap_or_default();
                    victims.push(Victim { net, part, breaks_at: amps, floating, volts: own });
                }
            }
        }
        LeakInput { volts, victims }
    }

    /// One net to keep the leak out of (`net`: an input of high impedance, a gate) and the leak current it can take (A), with each
    /// net's voltage over the circuit's run (`waves`, one time grid): the copper of every other net pushes the largest |V − V(net)|
    /// of the run, and a net the run has no voltage of is a guard at the net's own voltage. A guard driven at the input's voltage
    /// (a driven guard) is then at 0 V and leaks nothing in.
    pub fn for_net(net: &str, amps: f64, waves: &crate::creepage::CreepInput) -> Result<LeakInput, String> {
        if !(amps > 0.0 && amps.is_finite()) {
            return Err("許せる漏れの電流を 0 より大きい値で入れてください (例: 10p)".into());
        }
        let mine = waves.nets.iter().find(|(n, _)| n.eq_ignore_ascii_case(net)).ok_or_else(|| format!("回路図の過渡解析にネット {net} の電圧がありません"))?;
        let volts: Vec<(String, f64)> = waves
            .nets
            .iter()
            .filter(|(n, _)| !n.eq_ignore_ascii_case(net))
            .map(|(n, v)| (n.clone(), v.iter().zip(&mine.1).fold(0.0_f64, |m, (a, b)| m.max((a - b).abs()))))
            .collect();
        Ok(LeakInput { volts: vec![], victims: vec![Victim { net: mine.0.clone(), part: String::new(), breaks_at: amps, floating: vec![], volts }] })
    }
}

/// One high-voltage net's part of the leak into a gate.
#[derive(Clone, Debug)]
pub struct SourceShare {
    pub net: String,
    pub volts: f64,
    /// Current into the gate at 1 Ω/□ (A): its voltage times its conductance to the gate.
    pub current_at_1: f64,
    /// The narrowest gap between its copper and the gate's (mm) and where.
    pub gap_mm: f64,
    pub at: Point,
}

#[derive(Clone, Debug)]
pub struct VictimLeak {
    pub net: String,
    pub part: String,
    pub breaks_at: f64,
    /// Current into the gate at 1 Ω/□ (A); at ρs it is this over ρs.
    pub current_at_1: f64,
    /// The surface resistance below which the leak breaks the circuit (Ω/□).
    pub rho_break: f64,
    /// Largest first.
    pub sources: Vec<SourceShare>,
    /// Where most of the leak comes into the gate's copper.
    pub at: Point,
}

impl VictimLeak {
    /// The cleanest of `DIRT_LEVELS` that already breaks it (index), `None` when even the dirtiest does not.
    pub fn level(&self) -> Option<usize> {
        DIRT_LEVELS.iter().position(|l| l.0 < self.rho_break)
    }
}

#[derive(Clone, Debug)]
pub struct LeakMap {
    /// Weakest first (largest `rho_break`).
    pub victims: Vec<VictimLeak>,
    /// Gates that have no copper on an outer layer of the board (not placed or another name).
    pub missing: Vec<String>,
    /// The leak's current density over the solved regions, in dB under the strongest (NaN where not solved), on cells of `d` mm from
    /// (`x0`, `y0`), `w` × `h`.
    pub x0: f64,
    pub y0: f64,
    pub d: f64,
    pub w: usize,
    pub h: usize,
    pub db: Vec<f64>,
}

/// One copper shape on an outer layer with its net.
pub(crate) struct Shape {
    pub geo: Geo,
    pub net: usize,
    pub lo: Point,
    pub hi: Point,
    /// The pad it is (an index of `board.pads`), if it is one.
    pub pad: Option<usize>,
}

fn bounds(g: &Geo) -> (Point, Point) {
    match *g {
        Geo::Cap { a, b, r } => (Point::new(a.x.min(b.x) - r, a.y.min(b.y) - r), Point::new(a.x.max(b.x) + r, a.y.max(b.y) + r)),
        Geo::Rect { c, hw, hh, r } => (Point::new(c.x - hw - r, c.y - hh - r), Point::new(c.x + hw + r, c.y + hh + r)),
    }
}

fn shape(geo: Geo, net: usize, pad: Option<usize>) -> Shape {
    let (lo, hi) = bounds(&geo);
    Shape { geo, net, lo, hi, pad }
}
/// The copper of the two outer faces by net, with the pours and the holes: what the surface between copper sees.
pub(crate) struct OuterCopper {
    /// The nets by index; 0 is "no net" (bare copper).
    pub nets: Vec<String>,
    /// Pads, tracks and vias on the top `[0]` and bottom `[1]` faces.
    pub shapes: [Vec<Shape>; 2],
    /// The pours, as polygons with holes.
    pub fills: [Vec<(usize, crate::zonefill::FillShape)>; 2],
    /// Drilled holes and slots (no copper, no surface).
    pub holes: Vec<Geo>,
}

pub(crate) fn outer_copper(board: &Board) -> OuterCopper {
    let conn = crate::drc::connectivity(board);
    // the nets by index; 0 is "no net" (bare copper floats: taken as surface)
    let mut nets: Vec<String> = vec![String::new()];
    let mut net_of = |name: &str| -> usize {
        if name.is_empty() {
            return 0;
        }
        match nets.iter().position(|n| n.eq_ignore_ascii_case(name)) {
            Some(k) => k,
            None => {
                nets.push(name.to_string());
                nets.len() - 1
            }
        }
    };
    let outer = [Side::Top, Side::Bottom];
    let mut shapes: [Vec<Shape>; 2] = [vec![], vec![]];
    for (i, t) in board.tracks.iter().enumerate() {
        if let Some(k) = outer.iter().position(|&s| s == t.side) {
            shapes[k].push(shape(Geo::Cap { a: t.a, b: t.b, r: t.width / 2.0 }, net_of(conn.track_net(i).unwrap_or("")), None));
        }
    }
    for (i, p) in board.pads.iter().enumerate() {
        let net = net_of(if p.net.is_empty() { conn.pad_net(i).unwrap_or("") } else { &p.net });
        for (k, &s) in outer.iter().enumerate() {
            if p.drill.is_some() || p.side == s {
                shapes[k].push(shape(shape_geo(p.pos, p.shape), net, Some(i)));
            }
        }
    }
    for (i, v) in board.vias.iter().enumerate() {
        let net = net_of(if v.net.is_empty() { conn.via_net(i).unwrap_or("") } else { &v.net });
        for list in shapes.iter_mut() {
            list.push(shape(Geo::Cap { a: v.pos, b: v.pos, r: v.diameter / 2.0 }, net, None));
        }
    }
    // the pours, as polygons with holes
    let mut fills: [Vec<(usize, crate::zonefill::FillShape)>; 2] = [vec![], vec![]];
    for (side, net, pieces) in crate::zonefill::merged_fills(board, &conn) {
        if let Some(k) = outer.iter().position(|&s| s == side) {
            let n = net_of(&net);
            fills[k].extend(pieces.into_iter().map(|f| (n, f)));
        }
    }
    let holes: Vec<Geo> = board
        .holes
        .iter()
        .map(|h| {
            let (a, b) = h.ends();
            Geo::Cap { a, b, r: h.drill / 2.0 }
        })
        .collect();
    OuterCopper { nets, shapes, fills, holes }
}

/// The surface leakage into each gate of `input`.
pub fn leak_map(board: &Board, input: &LeakInput) -> Result<LeakMap, String> {
    if board.outline.len() < 3 {
        return Err("基板の外形がありません".into());
    }
    if input.victims.is_empty() {
        return Err("漏れで壊れるゲート・ベースがありません。回路図の「汚れの漏れの点検」で壊れる組が出たときに計算できます".into());
    }
    let OuterCopper { nets, shapes, fills, holes } = outer_copper(board);

    let mut out = vec![];
    let mut missing = vec![];
    let mut regions: Vec<Region> = vec![];
    let mut jobs: Vec<Job> = vec![];
    for (vi, v) in input.victims.iter().enumerate() {
        let Some(vn) = nets.iter().position(|n| n.eq_ignore_ascii_case(&v.net)) else {
            missing.push(v.net.clone());
            continue;
        };
        let mine: Vec<&Shape> = shapes.iter().flatten().filter(|s| s.net == vn).collect();
        if mine.is_empty() {
            missing.push(v.net.clone());
            continue;
        }
        let lo = mine.iter().fold(Point::new(f64::MAX, f64::MAX), |a, s| Point::new(a.x.min(s.lo.x), a.y.min(s.lo.y)));
        let hi = mine.iter().fold(Point::new(f64::MIN, f64::MIN), |a, s| Point::new(a.x.max(s.hi.x), a.y.max(s.hi.y)));
        let (blo, bhi) = board.outline.iter().fold((Point::new(f64::MAX, f64::MAX), Point::new(f64::MIN, f64::MIN)), |(a, b), p| {
            (Point::new(a.x.min(p.x), a.y.min(p.y)), Point::new(b.x.max(p.x), b.y.max(p.y)))
        });
        let (x0, y0) = ((lo.x - MARGIN).max(blo.x), (lo.y - MARGIN).max(blo.y));
        let (x1, y1) = ((hi.x + MARGIN).min(bhi.x), (hi.y + MARGIN).min(bhi.y));
        let cell = MIN_CELL.max(((x1 - x0) * (y1 - y0) / MAX_CELLS).sqrt());
        let (w, h) = ((((x1 - x0) / cell).ceil() as usize).max(2), (((y1 - y0) / cell).ceil() as usize).max(2));
        let table = if v.volts.is_empty() { &input.volts } else { &v.volts };
        let volts: Vec<f64> = (0..nets.len()).map(|k| table.iter().find(|(n, _)| n.eq_ignore_ascii_case(&nets[k])).map_or(0.0, |x| x.1.abs())).collect();
        let floating: Vec<usize> = v.floating.iter().filter_map(|f| nets.iter().position(|n| n.eq_ignore_ascii_case(f))).filter(|&k| k != vn).collect();

        jobs.push(Job { vi, vn, x0, y0, cell, w, h, volts, floating });
    }
    // each gate's two faces on their own threads
    let tasks: Vec<(usize, usize)> = (0..jobs.len()).flat_map(|j| [(j, 0), (j, 1)]).collect();
    let solved = crate::par::par_map(&tasks, |&(j, k)| solve_face(board, &shapes[k], &fills[k], &holes, &jobs[j]));
    for (j, job) in jobs.iter().enumerate() {
        let (v, vn, volts) = (&input.victims[job.vi], job.vn, &job.volts);
        let mut total = 0.0;
        let mut per_net = vec![0.0; nets.len()];
        let mut best_edge = (0.0, Point::new(0.0, 0.0));
        let mut density = vec![0.0f64; job.w * job.h];
        for face in solved.iter().zip(&tasks).filter(|(_, t)| t.0 == j).filter_map(|(f, _)| f.as_ref()) {
            total += face.current;
            if face.edge.0 > best_edge.0 {
                best_edge = face.edge;
            }
            for &(net, g) in &face.conductance {
                per_net[net] += g * volts[net];
            }
            for (c, d) in face.density.iter().enumerate() {
                density[c] = density[c].max(*d);
            }
        }
        let mut sources: Vec<SourceShare> = per_net
            .iter()
            .enumerate()
            .filter(|&(n, &c)| n != vn && n != 0 && c > 1e-6 * total.max(1e-300))
            .map(|(n, &c)| {
                let (gap_mm, at) = nearest(&shapes, &fills, n, vn);
                SourceShare { net: nets[n].clone(), volts: volts[n], current_at_1: c, gap_mm, at }
            })
            .collect();
        sources.sort_by(|a, b| b.current_at_1.total_cmp(&a.current_at_1));
        sources.truncate(6);
        let rho_break = if v.breaks_at > 0.0 { total / v.breaks_at } else { 0.0 };
        out.push(VictimLeak { net: v.net.clone(), part: v.part.clone(), breaks_at: v.breaks_at, current_at_1: total, rho_break, sources, at: best_edge.1 });
        regions.push(Region { x0: job.x0, y0: job.y0, d: job.cell, w: job.w, h: job.h, density });
    }
    out.sort_by(|a, b| b.rho_break.total_cmp(&a.rho_break));
    let (x0, y0, d, w, h, db) = combine(&regions);
    Ok(LeakMap { victims: out, missing, x0, y0, d, w, h, db })
}

/// One gate's region to solve.
struct Job {
    vi: usize,
    vn: usize,
    x0: f64,
    y0: f64,
    cell: f64,
    w: usize,
    h: usize,
    /// Each net's voltage (by index) as this gate sees it.
    volts: Vec<f64>,
    floating: Vec<usize>,
}

/// One face's answer for a gate.
struct FaceOut {
    current: f64,
    edge: (f64, Point),
    conductance: Vec<(usize, f64)>,
    density: Vec<f64>,
}

/// The gate's region on one face: the forward solve (the copper at its voltages, the gate at 0 V) for the current, where it enters and
/// the density; the adjoint one (the gate at 1 V, the rest at 0 V) for each net's conductance to the gate.
fn solve_face(board: &Board, shapes: &[Shape], fills: &[(usize, crate::zonefill::FillShape)], holes: &[Geo], job: &Job) -> Option<FaceOut> {
    let vn = job.vn;
    let grid = Grid::raster(board, shapes, fills, holes, job.x0, job.y0, job.cell, job.w, job.h);
    let sys = System::build(&grid, &job.floating);
    if sys.n == 0 || !grid.cell.contains(&(vn as i32)) {
        return None;
    }
    let volts = |net: usize| if net == vn { 0.0 } else { job.volts[net] };
    let fwd = sys.solve(volts);
    let (current, edge) = sys.current_into(&grid, &fwd, vn, volts);
    let adj = sys.solve(|net| if net == vn { 1.0 } else { 0.0 });
    let conductance = sys.conductances(&grid, &adj, vn);
    let density = sys.density(&grid, &fwd, volts);
    Some(FaceOut { current, edge, conductance, density })
}

/// The narrowest gap between two nets' copper on the outer layers (mm), and its middle.
fn nearest(shapes: &[Vec<Shape>; 2], fills: &[Vec<(usize, crate::zonefill::FillShape)>; 2], a: usize, b: usize) -> (f64, Point) {
    let mut best = (f64::INFINITY, Point::new(0.0, 0.0));
    for (list, fill) in shapes.iter().zip(fills) {
        // a net's copper on this face: its pads and tracks, and the edges of its pours
        let copper = |net: usize| -> Vec<Geo> {
            let mut g: Vec<Geo> = list.iter().filter(|s| s.net == net).map(|s| s.geo).collect();
            for (_, f) in fill.iter().filter(|(n, _)| *n == net) {
                for ring in std::iter::once(&f.outer).chain(&f.holes) {
                    g.extend(ring.iter().zip(ring.iter().cycle().skip(1)).map(|(&p, &q)| Geo::Cap { a: p, b: q, r: 0.0 }));
                }
            }
            g
        };
        let (xa, xb) = (copper(a), copper(b));
        for x in &xa {
            for y in &xb {
                let d = dist(x, y);
                if d < best.0 {
                    best = (d, mid_between(x, y));
                }
            }
        }
    }
    best
}

fn centre(g: &Geo) -> Point {
    match *g {
        Geo::Cap { a, b, .. } => Point::new((a.x + b.x) / 2.0, (a.y + b.y) / 2.0),
        Geo::Rect { c, .. } => c,
    }
}

/// Roughly the middle of the gap between two shapes: the point between their nearest cores.
fn mid_between(x: &Geo, y: &Geo) -> Point {
    let p = crate::drc::geo::gap_point(x, y);
    if p.x.is_finite() { p } else { let (a, b) = (centre(x), centre(y)); Point::new((a.x + b.x) / 2.0, (a.y + b.y) / 2.0) }
}

/// One gate's solved region with the leak's current density per cell (A/mm at 1 Ω/□).
struct Region {
    x0: f64,
    y0: f64,
    d: f64,
    w: usize,
    h: usize,
    density: Vec<f64>,
}

/// The regions on one grid (the finest cell, at most 600 cells a side), in dB under the strongest.
fn combine(regions: &[Region]) -> (f64, f64, f64, usize, usize, Vec<f64>) {
    if regions.is_empty() {
        return (0.0, 0.0, 1.0, 0, 0, vec![]);
    }
    let x0 = regions.iter().map(|r| r.x0).fold(f64::MAX, f64::min);
    let y0 = regions.iter().map(|r| r.y0).fold(f64::MAX, f64::min);
    let x1 = regions.iter().map(|r| r.x0 + r.w as f64 * r.d).fold(f64::MIN, f64::max);
    let y1 = regions.iter().map(|r| r.y0 + r.h as f64 * r.d).fold(f64::MIN, f64::max);
    let d = regions.iter().map(|r| r.d).fold(f64::MAX, f64::min).max((x1 - x0).max(y1 - y0) / 600.0);
    let (w, h) = ((((x1 - x0) / d).ceil() as usize).max(1), (((y1 - y0) / d).ceil() as usize).max(1));
    // each map cell takes the value of the region cell under its centre (the regions' cells may be coarser than the map's)
    let mut grid = vec![0.0f64; w * h];
    for r in regions {
        let i0 = ((r.x0 - x0) / d).floor().max(0.0) as usize;
        let j0 = ((r.y0 - y0) / d).floor().max(0.0) as usize;
        let i1 = (((r.x0 + r.w as f64 * r.d - x0) / d).ceil() as usize).min(w);
        let j1 = (((r.y0 + r.h as f64 * r.d - y0) / d).ceil() as usize).min(h);
        for gj in j0..j1 {
            for gi in i0..i1 {
                let (x, y) = (x0 + (gi as f64 + 0.5) * d, y0 + (gj as f64 + 0.5) * d);
                let (fi, fj) = ((x - r.x0) / r.d, (y - r.y0) / r.d);
                if fi < 0.0 || fj < 0.0 || fi >= r.w as f64 || fj >= r.h as f64 {
                    continue;
                }
                let v = r.density[fj as usize * r.w + fi as usize];
                let c = &mut grid[gj * w + gi];
                *c = c.max(v);
            }
        }
    }
    let top = grid.iter().cloned().fold(0.0, f64::max);
    let db = grid.iter().map(|&v| if v > 0.0 && top > 0.0 { 20.0 * (v / top).log10() } else { f64::NAN }).collect();
    (x0, y0, d, w, h, db)
}

/// What each cell of a layer's region is.
const OFF: i32 = -2;
const BARE: i32 = -1;

struct Grid {
    x0: f64,
    y0: f64,
    d: f64,
    w: usize,
    h: usize,
    /// `OFF` (no surface: outside the board, a hole), `BARE`, or the net index of the copper.
    cell: Vec<i32>,
}

impl Grid {
    #[allow(clippy::too_many_arguments)]
    fn raster(board: &Board, shapes: &[Shape], fills: &[(usize, crate::zonefill::FillShape)], holes: &[Geo], x0: f64, y0: f64, d: f64, w: usize, h: usize) -> Grid {
        let at = |i: usize, j: usize| Point::new(x0 + (i as f64 + 0.5) * d, y0 + (j as f64 + 0.5) * d);
        let mut cell = vec![BARE; w * h];
        for j in 0..h {
            for i in 0..w {
                if !inside_polygon(&board.outline, at(i, j)) {
                    cell[j * w + i] = OFF;
                }
            }
        }
        // the cells a box covers
        let span = |lo: Point, hi: Point| {
            let i0 = (((lo.x - x0) / d).floor().max(0.0) as usize).min(w);
            let i1 = (((hi.x - x0) / d).ceil().max(0.0) as usize).min(w);
            let j0 = (((lo.y - y0) / d).floor().max(0.0) as usize).min(h);
            let j1 = (((hi.y - y0) / d).ceil().max(0.0) as usize).min(h);
            (i0, i1, j0, j1)
        };
        for (net, f) in fills {
            let (lo, hi) = f.outer.iter().fold((Point::new(f64::MAX, f64::MAX), Point::new(f64::MIN, f64::MIN)), |(a, b), p| {
                (Point::new(a.x.min(p.x), a.y.min(p.y)), Point::new(b.x.max(p.x), b.y.max(p.y)))
            });
            let (i0, i1, j0, j1) = span(lo, hi);
            for j in j0..j1 {
                for i in i0..i1 {
                    let p = at(i, j);
                    if cell[j * w + i] == BARE && inside_polygon(&f.outer, p) && !f.holes.iter().any(|hole| inside_polygon(hole, p)) {
                        cell[j * w + i] = *net as i32;
                    }
                }
            }
        }
        for s in shapes {
            if s.net == 0 {
                continue;
            }
            let (i0, i1, j0, j1) = span(s.lo, s.hi);
            for j in j0..j1 {
                for i in i0..i1 {
                    let p = at(i, j);
                    if cell[j * w + i] == BARE && dist(&s.geo, &Geo::Cap { a: p, b: p, r: 0.0 }) <= 0.0 {
                        cell[j * w + i] = s.net as i32;
                    }
                }
            }
        }
        for g in holes {
            let (lo, hi) = bounds(g);
            let (i0, i1, j0, j1) = span(lo, hi);
            for j in j0..j1 {
                for i in i0..i1 {
                    let p = at(i, j);
                    if dist(g, &Geo::Cap { a: p, b: p, r: 0.0 }) <= 0.0 {
                        cell[j * w + i] = OFF;
                    }
                }
            }
        }
        Grid { x0, y0, d, w, h, cell }
    }

    fn neighbours(&self, c: usize) -> impl Iterator<Item = usize> + '_ {
        let (i, j) = (c % self.w, c / self.w);
        [(i > 0).then(|| c - 1), (i + 1 < self.w).then(|| c + 1), (j > 0).then(|| c - self.w), (j + 1 < self.h).then(|| c + self.w)].into_iter().flatten()
    }
}

/// The sheet's equations: one unknown per bare cell, and one per floating net (all its cells one conductor). The neighbours and the
/// fixed copper each unknown touches are kept packed (`start` gives each unknown's run in `nb` and in `fix`).
struct System {
    n: usize,
    /// The unknown of each cell (`usize::MAX` for fixed copper and for no surface).
    var: Vec<usize>,
    diag: Vec<f64>,
    nb_start: Vec<usize>,
    /// Neighbouring unknowns (once per shared cell edge).
    nb: Vec<u32>,
    fix_start: Vec<usize>,
    /// The fixed copper each unknown touches: (net, number of cell edges).
    fix: Vec<(u32, f64)>,
}

impl System {
    fn build(g: &Grid, floating: &[usize]) -> System {
        let mut var = vec![usize::MAX; g.cell.len()];
        let mut n = 0;
        // the floating nets first, one unknown each
        let mut float_var = vec![];
        for &f in floating {
            if g.cell.contains(&(f as i32)) {
                float_var.push((f as i32, n));
                n += 1;
            }
        }
        for (c, &k) in g.cell.iter().enumerate() {
            if k == BARE {
                var[c] = n;
                n += 1;
            } else if k >= 0
                && let Some(&(_, v)) = float_var.iter().find(|(f, _)| *f == k)
            {
                var[c] = v;
            }
        }
        // each unknown's cells: one for a bare cell, all of a floating net's
        let mut cells_of: Vec<Vec<usize>> = vec![vec![]; n];
        for (c, &a) in var.iter().enumerate() {
            if a != usize::MAX {
                cells_of[a].push(c);
            }
        }
        let mut diag = vec![0.0; n];
        let (mut nb_start, mut nb, mut fix_start, mut fix) = (Vec::with_capacity(n + 1), Vec::with_capacity(4 * n), Vec::with_capacity(n + 1), vec![]);
        let mut mine: Vec<(u32, f64)> = vec![];
        for a in 0..n {
            nb_start.push(nb.len());
            fix_start.push(fix.len());
            mine.clear();
            for &c in &cells_of[a] {
                for o in g.neighbours(c) {
                    let ko = g.cell[o];
                    if ko == OFF {
                        continue;
                    }
                    let b = var[o];
                    if b == a {
                        continue; // inside one floating conductor
                    }
                    diag[a] += 1.0;
                    if b == usize::MAX {
                        match mine.iter_mut().find(|(m, _)| *m == ko as u32) {
                            Some(e) => e.1 += 1.0,
                            None => mine.push((ko as u32, 1.0)),
                        }
                    } else {
                        nb.push(b as u32);
                    }
                }
            }
            fix.extend_from_slice(&mine);
        }
        nb_start.push(nb.len());
        fix_start.push(fix.len());
        System { n, var, diag, nb_start, nb, fix_start, fix }
    }

    /// The unknowns' voltages with the fixed copper at `v(net)`: Jacobi-preconditioned conjugate gradients.
    fn solve(&self, v: impl Fn(usize) -> f64) -> Vec<f64> {
        let n = self.n;
        let b: Vec<f64> = (0..n).map(|i| self.fix[self.fix_start[i]..self.fix_start[i + 1]].iter().map(|&(net, w)| w * v(net as usize)).sum()).collect();
        let mut x = vec![0.0; n];
        let bn = b.iter().map(|v| v * v).sum::<f64>().sqrt();
        if bn == 0.0 {
            return x;
        }
        let inv: Vec<f64> = self.diag.iter().map(|&d| if d > 0.0 { 1.0 / d } else { 0.0 }).collect();
        let mut r = b;
        let mut z: Vec<f64> = r.iter().zip(&inv).map(|(a, b)| a * b).collect();
        let mut p = z.clone();
        let mut rz: f64 = r.iter().zip(&z).map(|(a, b)| a * b).sum();
        let mut ap = vec![0.0; n];
        for _ in 0..(4 * n).clamp(200, 20_000) {
            for (i, out) in ap.iter_mut().enumerate() {
                let mut s = self.diag[i] * p[i];
                for &j in &self.nb[self.nb_start[i]..self.nb_start[i + 1]] {
                    s -= p[j as usize];
                }
                *out = s;
            }
            let pap: f64 = p.iter().zip(&ap).map(|(a, b)| a * b).sum();
            if pap <= 0.0 {
                break;
            }
            let alpha = rz / pap;
            let mut rr = 0.0;
            let mut rz2 = 0.0;
            for i in 0..n {
                x[i] += alpha * p[i];
                r[i] -= alpha * ap[i];
                z[i] = r[i] * inv[i];
                rr += r[i] * r[i];
                rz2 += r[i] * z[i];
            }
            if rr.sqrt() < 1e-7 * bn {
                break;
            }
            let beta = rz2 / rz;
            rz = rz2;
            for i in 0..n {
                p[i] = z[i] + beta * p[i];
            }
        }
        x
    }

    /// A cell's voltage: its unknown's, or its fixed copper's.
    fn volt(&self, g: &Grid, x: &[f64], c: usize, v: &impl Fn(usize) -> f64) -> Option<f64> {
        match (g.cell[c], self.var[c]) {
            (OFF, _) => None,
            (_, a) if a != usize::MAX => Some(x[a]),
            (k, _) => Some(v(k as usize)),
        }
    }

    /// The current into the victim's copper (A at 1 Ω/□) and its largest single cell edge (current, place).
    fn current_into(&self, g: &Grid, x: &[f64], victim: usize, v: impl Fn(usize) -> f64) -> (f64, (f64, Point)) {
        let mut total = 0.0;
        let mut best = (0.0, Point::new(0.0, 0.0));
        for (c, &k) in g.cell.iter().enumerate() {
            if k != victim as i32 {
                continue;
            }
            for nb in g.neighbours(c) {
                if g.cell[nb] == victim as i32 {
                    continue;
                }
                let Some(u) = self.volt(g, x, nb, &v) else { continue };
                total += u;
                if u > best.0 {
                    let (i, j) = ((c % g.w + nb % g.w) as f64 / 2.0, (c / g.w + nb / g.w) as f64 / 2.0);
                    best = (u, Point::new(g.x0 + (i + 0.5) * g.d, g.y0 + (j + 0.5) * g.d));
                }
            }
        }
        (total, best)
    }

    /// With the victim at 1 V and the rest at 0 V: the current into each net's fixed copper (its conductance to the victim, S at 1 Ω/□).
    fn conductances(&self, g: &Grid, x: &[f64], victim: usize) -> Vec<(usize, f64)> {
        let mut out: Vec<(usize, f64)> = vec![];
        for (c, &k) in g.cell.iter().enumerate() {
            if k < 0 || k == victim as i32 || self.var[c] != usize::MAX {
                continue;
            }
            let mut s = 0.0;
            for nb in g.neighbours(c) {
                if g.cell[nb] == k {
                    continue;
                }
                if let Some(u) = self.volt(g, x, nb, &|net| if net == victim { 1.0 } else { 0.0 }) {
                    s += u;
                }
            }
            if s > 0.0 {
                match out.iter_mut().find(|(m, _)| *m == k as usize) {
                    Some(e) => e.1 += s,
                    None => out.push((k as usize, s)),
                }
            }
        }
        out
    }

    /// The current density in each bare cell (A per mm of width at 1 Ω/□): the voltage's gradient over the cell.
    fn density(&self, g: &Grid, x: &[f64], v: impl Fn(usize) -> f64) -> Vec<f64> {
        let mut out = vec![0.0; g.cell.len()];
        for (c, &k) in g.cell.iter().enumerate() {
            if k != BARE {
                continue;
            }
            let Some(u) = self.volt(g, x, c, &v) else { continue };
            let (i, j) = (c % g.w, c / g.w);
            let side = |o: Option<usize>| o.and_then(|nb| self.volt(g, x, nb, &v)).map(|w| w - u);
            let gx = [side((i + 1 < g.w).then(|| c + 1)), side((i > 0).then(|| c - 1)).map(|d| -d)].into_iter().flatten().fold((0.0, 0), |a, d| (a.0 + d, a.1 + 1));
            let gy = [side((j + 1 < g.h).then(|| c + g.w)), side((j > 0).then(|| c - g.w)).map(|d| -d)].into_iter().flatten().fold((0.0, 0), |a, d| (a.0 + d, a.1 + 1));
            let (ex, ey) = (if gx.1 > 0 { gx.0 / gx.1 as f64 } else { 0.0 }, if gy.1 > 0 { gy.0 / gy.1 as f64 } else { 0.0 });
            out[c] = ex.hypot(ey) / g.d;
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 30 × 20 mm board: a 280 V track and a gate pad `gap` mm apart, a GND track between them when `guard`.
    fn board(gap: f64, guard: bool) -> Board {
        let mut b = Board::new("t", 30.0, 20.0);
        b.tracks.push(Track { side: Side::Top, a: Point::new(4.0, 10.0), b: Point::new(25.0, 10.0), width: 0.5 });
        let mut hv = Pad::new(Point::new(4.0, 10.0), PadShape::Rect { w: 1.0, h: 1.0 }, None, Side::Top);
        hv.net = "HV".into();
        b.pads.push(hv);
        let y = 10.25 + gap + 0.5;
        let mut g = Pad::new(Point::new(15.0, y), PadShape::Rect { w: 4.0, h: 1.0 }, None, Side::Top);
        g.net = "G".into();
        b.pads.push(g);
        if guard {
            let mut p = Pad::new(Point::new(28.0, 2.0), PadShape::Rect { w: 1.0, h: 1.0 }, None, Side::Top);
            p.net = "GND".into();
            b.pads.push(p);
            let yg = 10.25 + gap / 2.0;
            b.tracks.push(Track { side: Side::Top, a: Point::new(28.0, 2.0), b: Point::new(28.0, yg), width: 0.2 });
            b.tracks.push(Track { side: Side::Top, a: Point::new(2.0, yg), b: Point::new(28.0, yg), width: 0.2 });
        }
        b
    }

    fn input() -> LeakInput {
        LeakInput { volts: vec![("HV".into(), 280.0)], victims: vec![Victim { net: "G".into(), part: "Q1".into(), breaks_at: 280.0 / 470e3, floating: vec![], volts: vec![] }] }
    }

    /// Two long parallel edges 4 mm long and 1 mm apart: about 1/4 square between them (plus the fringe round the ends), so
    /// 280 V leaks some 280 × 4 ÷ ρs (a little more with the fringe), and the gate breaks below about 4·470 kΩ ≈ 2 MΩ/□.
    /// A net and a current given by hand (an input of a meter): the other copper pushes its voltage difference from the input, and a
    /// guard track driven at the input's own voltage takes the leak away as a grounded one does.
    #[test]
    fn a_net_and_a_current_given_by_hand() {
        let waves = |guard: f64| crate::creepage::CreepInput::from_signals([("V(HV)", &[0.0, 280.0][..]), ("V(G)", &[0.0, 2.0][..]), ("V(GND)", &[0.0, 0.0][..]), ("V(GRD)", &[0.0, guard][..])]);
        let i = LeakInput::for_net("g", 10e-12, &waves(0.0)).unwrap();
        let v = &i.victims[0];
        assert_eq!((v.net.as_str(), v.breaks_at), ("G", 10e-12));
        assert!(v.volts.iter().any(|(n, x)| n == "HV" && (*x - 278.0).abs() < 1e-9) && v.volts.iter().any(|(n, x)| n == "GND" && (*x - 2.0).abs() < 1e-9));
        let m = leak_map(&board(1.0, false), &i).unwrap();
        // 10 pA from 278 V over ~0.2 squares: past even a clean board's 1 TΩ/□
        assert!(m.victims[0].rho_break > 1e12 && m.victims[0].level() == Some(0), "{}", m.victims[0].rho_break);
        // the guard track named GRD driven at the input's voltage, or at 0 V: either takes nearly all
        let mut b = board(1.0, true);
        for p in b.pads.iter_mut().filter(|p| p.net == "GND") {
            p.net = "GRD".into();
        }
        for driven in [2.0, 0.0] {
            let g = leak_map(&b, &LeakInput::for_net("G", 10e-12, &waves(driven)).unwrap()).unwrap();
            assert!(g.victims[0].current_at_1 < 0.1 * m.victims[0].current_at_1, "{driven}: {}", g.victims[0].current_at_1);
        }
        assert!(LeakInput::for_net("X", 1e-12, &waves(0.0)).is_err() && LeakInput::for_net("G", 0.0, &waves(0.0)).is_err());
    }

    #[test]
    fn a_gate_beside_a_bus_breaks_once_the_surface_is_dirty_enough() {
        let m = leak_map(&board(1.0, false), &input()).unwrap();
        let v = &m.victims[0];
        let squares = 280.0 / v.current_at_1;
        assert!((0.12..0.25).contains(&squares), "squares {squares}");
        assert!((1.9e6..4.0e6).contains(&v.rho_break), "{}", v.rho_break);
        assert_eq!(v.level(), Some(3), "a water film or salt breaks it, ordinary dirt not");
        assert_eq!(v.sources[0].net, "HV");
        assert!((v.sources[0].gap_mm - 1.0).abs() < 0.01, "{}", v.sources[0].gap_mm);
        // twice the gap: about half the current
        let far = leak_map(&board(2.0, false), &input()).unwrap();
        let ratio = v.current_at_1 / far.victims[0].current_at_1;
        assert!((1.5..2.3).contains(&ratio), "{ratio}");
    }

    /// A GND track between them takes almost all the leak: the gate takes a few percent of what it did.
    #[test]
    fn a_guard_between_takes_the_leak_away() {
        let bare = leak_map(&board(2.0, false), &input()).unwrap();
        let guarded = leak_map(&board(2.0, true), &input()).unwrap();
        let (a, b) = (bare.victims[0].current_at_1, guarded.victims[0].current_at_1);
        assert!(b < 0.1 * a, "bare {a}, guarded {b}");
        assert!(guarded.victims[0].rho_break < bare.victims[0].rho_break / 10.0);
    }

    /// A floating driver net between them is no guard: it passes the leak on (the gate takes more than with nothing between).
    #[test]
    fn a_floating_net_between_is_no_guard() {
        let mut inp = input();
        inp.victims[0].floating = vec!["GND".into()];
        let bare = leak_map(&board(2.0, false), &input()).unwrap();
        let fl = leak_map(&board(2.0, true), &inp).unwrap();
        assert!(fl.victims[0].current_at_1 > 0.9 * bare.victims[0].current_at_1, "{} vs {}", fl.victims[0].current_at_1, bare.victims[0].current_at_1);
    }

    /// A 280 V pour (touching its pad) whose edge is 1.5 mm from the gate: the gap is measured to the pour's edge, not to the pad.
    #[test]
    fn the_gap_to_a_pour_is_to_its_edge() {
        let mut b = Board::new("t", 30.0, 20.0);
        let mut hv = Pad::new(Point::new(4.0, 4.0), PadShape::Rect { w: 1.0, h: 1.0 }, None, Side::Top);
        hv.net = "HV".into();
        b.pads.push(hv);
        let mut z = Zone::new("HV", Side::Top, vec![Point::new(2.0, 2.0), Point::new(26.0, 2.0), Point::new(26.0, 9.0), Point::new(2.0, 9.0)]);
        z.clearance = 0.3;
        b.zones.push(z);
        let mut g = Pad::new(Point::new(15.0, 11.0), PadShape::Rect { w: 4.0, h: 1.0 }, None, Side::Top);
        g.net = "G".into();
        b.pads.push(g);
        let m = leak_map(&b, &input()).unwrap();
        let s = &m.victims[0].sources[0];
        assert_eq!(s.net, "HV");
        assert!((s.gap_mm - 1.5).abs() < 0.05, "{}", s.gap_mm);
    }
}
