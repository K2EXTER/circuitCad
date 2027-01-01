//! Negotiated routing (L. McMurchie, C. Ebeling, "PathFinder", FPGA '95): every net is routed at first as if the others were not
//! there; the places several nets want get dearer round by round, and the nets on them are routed again, until each place has one
//! net. The order the nets come in then decides much less than when each takes its room for good, which is what leaves
//! connections open on a crowded board. `autoroute_sized` turns to it when its own runs leave some.
//!
//! What is left contested is taken off the board, every wire is checked by the DRC as it is put on, and the caller's router
//! finishes what stays open.

use super::*;

/// How the prices grow.
#[derive(Clone, Debug)]
pub struct Negotiation {
    pub rounds: usize,
    /// The price of a contested place in the first round, what it is multiplied by in each next, and the most it gets to.
    pub first: f32,
    pub grow: f32,
    pub most: f32,
    /// What a place that was contested keeps on costing, a round.
    pub history: f32,
    /// How much the search trusts the straight distance to the goal: over 1 it looks at less and may miss the cheapest way.
    pub trust: f32,
    /// No round is started after this long.
    pub budget: std::time::Duration,
}

impl Default for Negotiation {
    fn default() -> Self {
        Negotiation { rounds: 60, first: 0.5, grow: 1.4, most: 1000.0, history: 0.4, trust: 1.3, budget: std::time::Duration::from_secs(30) }
    }
}

/// What a run came to.
#[derive(Clone, Debug, Default)]
pub struct Outcome {
    pub rounds: usize,
    /// Nets still contested at the end of each round.
    pub contested: Vec<usize>,
    /// Nets taken off at the end because they were contested, and wires the DRC refused.
    pub dropped: usize,
    pub refused: usize,
    pub seconds: f64,
}

/// The most states (kinds of wire * layers * cells) the tables are made for.
const MOST_STATES: usize = 40_000_000;

/// One joined piece of a net: the states (layer * cells + cell) from the copper already joined to the next terminal.
struct Leg {
    path: Vec<u32>,
    /// The wire it is drawn with (`Field::kinds`).
    kind: usize,
    /// The pads at its ends (it may start on the net's own track instead), and how it leaves them.
    from: Option<(usize, EndCell)>,
    to: (usize, EndCell),
    /// The states under the straight leads out of the pads, and whether the lead runs beside the grid's line.
    leads: Vec<(u32, bool)>,
}

struct Job {
    net: i32,
    kind: usize,
    /// The terminals: pads joined already, by index.
    terminals: Vec<Vec<usize>>,
    span: f64,
    legs: Vec<Leg>,
    /// Terminals no way leads to with a wire, by its place in `ways` (the prices close no way, so they need not be looked for again).
    dead: Vec<(usize, usize)>,
}

/// The wires a net of kind `kind` is tried with, one after the other: its own, then the plain one; with straight leads out of the
/// pads, then without.
fn ways(kind: usize) -> Vec<(usize, bool)> {
    let own = [(kind, true), (kind, false)];
    if kind == 0 { own.to_vec() } else { own.into_iter().chain([(0, true), (0, false)]).collect() }
}

type Cells = Vec<(i32, i32)>;

/// Cells nearer than `r` to a centre `off` cells aside on both axes, as (dx, dy).
fn disc(r: f64, g: f64, off: f64) -> Cells {
    let n = (r / g).ceil() as i32 + 1;
    (-n..=n).flat_map(|y| (-n..=n).map(move |x| (x, y))).filter(|(x, y)| (*x as f64 - off).hypot(*y as f64 - off) * g < r).collect()
}

/// What wires of one kind keep free for those of another: round a track's centre for a track's (on a cell, half way along a diagonal
/// step, beside the grid's line) and for a via's, and round a via's centre for a track's and for a via's.
struct Room {
    tt: Cells,
    tt_mid: Cells,
    tt_off: Cells,
    tv: Cells,
    vt: Cells,
    vv: Cells,
}

/// The tables of one kind of wire: how many nets stand in the way of a track's centre and of a via's, per layer and cell.
struct Table {
    trk: Vec<u16>,
    via: Vec<u16>,
    seen_t: Vec<u32>,
    seen_v: Vec<u32>,
}

struct Field {
    nx: usize,
    nn: usize,
    nl: usize,
    tables: Vec<Table>,
    /// `rooms[a][b]`: what a wire of kind `a` keeps free for one of kind `b`.
    rooms: Vec<Vec<Room>>,
    /// What a place costs more for having been contested before.
    past: Vec<f32>,
    tick: u32,
}

impl Field {
    /// Puts a net's wires on the tables (or takes them off): a cell counts a net once.
    fn stamp(&mut self, legs: &[Leg], add: bool) {
        self.tick += 1;
        let (nx, nn, nl, tick) = (self.nx as i32, self.nn, self.nl, self.tick);
        let ny = (nn / self.nx) as i32;
        let put = |grid: &mut [u16], seen: &mut [u32], l: usize, x: i32, y: i32, d: &[(i32, i32)], sx: i32, sy: i32| {
            for (dx, dy) in d {
                let (i, j) = (x + dx * sx, y + dy * sy);
                if i < 0 || j < 0 || i >= nx || j >= ny {
                    continue;
                }
                let k = l * nn + (j * nx + i) as usize;
                if seen[k] != tick {
                    seen[k] = tick;
                    grid[k] = if add { grid[k] + 1 } else { grid[k] - 1 };
                }
            }
        };
        let at = |s: u32| (s as usize / nn, (s as usize % nn) as i32 % nx, (s as usize % nn) as i32 / nx);
        for (b, t) in self.tables.iter_mut().enumerate() {
            for leg in legs {
                let room = &self.rooms[leg.kind][b];
                for (s, off) in &leg.leads {
                    let (l, x, y) = at(*s);
                    put(&mut t.trk, &mut t.seen_t, l, x, y, if *off { &room.tt_off } else { &room.tt }, 1, 1);
                    put(&mut t.via, &mut t.seen_v, l, x, y, &room.tv, 1, 1);
                }
                for (k, s) in leg.path.iter().enumerate() {
                    let (l, x, y) = at(*s);
                    put(&mut t.trk, &mut t.seen_t, l, x, y, &room.tt, 1, 1);
                    put(&mut t.via, &mut t.seen_v, l, x, y, &room.tv, 1, 1);
                    let Some(n) = leg.path.get(k + 1) else { continue };
                    let (m, u, v) = at(*n);
                    if m != l {
                        for q in 0..nl {
                            put(&mut t.trk, &mut t.seen_t, q, x, y, &room.vt, 1, 1);
                            put(&mut t.via, &mut t.seen_v, q, x, y, &room.vv, 1, 1);
                        }
                    } else if u != x && v != y {
                        put(&mut t.trk, &mut t.seen_t, l, x, y, &room.tt_mid, u - x, v - y);
                    }
                }
            }
        }
    }

    /// How many of the net's own places another net wants too (the net itself is on the tables).
    fn contested(&self, legs: &[Leg], mut mark: impl FnMut(usize)) -> usize {
        let mut n = 0;
        for leg in legs {
            let t = &self.tables[leg.kind];
            for (s, _) in &leg.leads {
                if t.trk[*s as usize] > 1 {
                    n += 1;
                    mark(*s as usize);
                }
            }
            for (k, s) in leg.path.iter().enumerate() {
                let s = *s as usize;
                let crossing = leg.path.get(k + 1).is_some_and(|t| *t as usize / self.nn != s / self.nn);
                if t.trk[s] > 1 || (crossing && (0..self.nl).any(|l| t.via[l * self.nn + s % self.nn] > 1)) {
                    n += 1;
                    mark(s);
                }
            }
        }
        n
    }
}

/// The tables of the search; an entry counts when its stamp is the search's.
struct Search {
    cost: Vec<f32>,
    from: Vec<u32>,
    stamp: Vec<u32>,
    goal: Vec<u32>,
    /// Which of `goals` a goal cell is.
    goal_of: Vec<u32>,
    tick: u32,
}

/// The board as the search sees it.
struct Setting<'a> {
    /// Per kind: the options and the grid of the copper that stays.
    kinds: &'a [RouteOptions],
    grids: Vec<Grid>,
    /// Per kind and pad: the ways out of the pad, with straight leads and without.
    ends: Vec<[Vec<Vec<EndCell>>; 2]>,
}

/// [`negotiate`] with a few ways of raising the prices side by side; the one that leaves the fewest connections open is kept (the
/// first when equal). On a crowded board the same way ends with none or with a dozen open, by chance, so that one try says little.
pub fn negotiate_best(board: &mut Board, opt: &RouteOptions, own: &[(String, RouteOptions)]) -> Outcome {
    let how = |trust: f32, grow: f32, history: f32| Negotiation { trust, grow, history, ..Default::default() };
    let tries = [how(1.3, 1.4, 0.4), how(1.0, 1.4, 0.4), how(1.7, 1.4, 0.4), how(1.3, 1.25, 0.8)];
    // the first of them that has connected everything: those after it need not go on (those before it may still, so that the choice
    // does not hang on which thread was quicker)
    let whole = std::sync::atomic::AtomicUsize::new(usize::MAX);
    let numbered: Vec<(usize, Negotiation)> = tries.into_iter().enumerate().collect();
    let done = crate::par::par_map(&numbered, |(i, h)| {
        let mut b = board.clone();
        let out = negotiate(&mut b, opt, own, h, &|| whole.load(std::sync::atomic::Ordering::Relaxed) < *i);
        let open = pad_ratsnest(&b).iter().filter(|w| !opt.skip.contains(&w.net)).count();
        if open == 0 {
            whole.fetch_min(*i, std::sync::atomic::Ordering::Relaxed);
        }
        (open, b, out)
    });
    let Some((_, b, out)) = done.into_iter().min_by_key(|d| d.0) else { return Outcome::default() };
    *board = b;
    out
}

/// Routes the open connections of the board by negotiation, except those of the nets in `opt.skip`. `own` has the options of the
/// nets with a width, a via or a clearance of their own; where such a wire has no way in at all (a wide one between the legs of an
/// IC) that piece is made as the others are. The board gets what the DRC lets on. `stop`: asked before each round and net.
pub fn negotiate(board: &mut Board, opt: &RouteOptions, own: &[(String, RouteOptions)], how: &Negotiation, stop: &dyn Fn() -> bool) -> Outcome {
    let start = std::time::Instant::now();
    let mut out = Outcome::default();
    // the kinds of wire
    let key = |o: &RouteOptions| (o.track_width, o.via_diameter, o.via_drill, o.clearance.unwrap_or(0.0), o.class.clone());
    let mut kinds: Vec<RouteOptions> = vec![opt.clone()];
    let mut kind_of: std::collections::BTreeMap<&str, usize> = Default::default();
    for (n, o) in own {
        let k = kinds.iter().position(|x| key(x) == key(o)).unwrap_or_else(|| {
            kinds.push(RouteOptions { grid: opt.grid, ..o.clone() });
            kinds.len() - 1
        });
        kind_of.insert(n, k);
    }
    let mut nets: Vec<String> = vec![];
    let mut grids = vec![];
    for k in &kinds {
        let Some(g) = build_grid(board, k, &mut nets) else { return out };
        if g.nx * g.ny * g.layers.len() * kinds.len() > MOST_STATES {
            return out;
        }
        grids.push(g);
    }
    let (nx, nn, nl, g) = (grids[0].nx, grids[0].nx * grids[0].ny, grids[0].layers.len(), grids[0].g);
    let conn = connectivity(board);
    let mut jobs: Vec<Job> = vec![];
    for (k, name) in nets.iter().enumerate().filter(|(_, n)| !opt.skip.contains(n)) {
        let mut groups: std::collections::BTreeMap<usize, Vec<usize>> = Default::default();
        for (i, _) in board.pads.iter().enumerate().filter(|(_, p)| p.net == *name) {
            groups.entry(conn.pad_group(i)).or_default().push(i);
        }
        if groups.len() < 2 {
            continue;
        }
        let at: Vec<Point> = groups.values().flatten().map(|i| board.pads[*i].pos).collect();
        let (x0, x1) = at.iter().fold((f64::MAX, f64::MIN), |a, p| (a.0.min(p.x), a.1.max(p.x)));
        let (y0, y1) = at.iter().fold((f64::MAX, f64::MIN), |a, p| (a.0.min(p.y), a.1.max(p.y)));
        jobs.push(Job { net: k as i32 + 1, kind: kind_of.get(name.as_str()).copied().unwrap_or(0), terminals: groups.into_values().collect(), span: x1 - x0 + y1 - y0, legs: vec![], dead: vec![] });
    }
    jobs.sort_by(|a, b| a.span.total_cmp(&b.span).then(a.net.cmp(&b.net)));
    let ends = kinds
        .iter()
        .zip(&grids)
        .map(|(o, g)| [o.pad_lead, None].map(|lead| board.pads.iter().map(|p| nets.iter().position(|n| *n == p.net).map_or(vec![], |k| end_cells(g, p, k as i32 + 1, lead, Some(o.track_width)))).collect()))
        .collect();
    let set = Setting { kinds: &kinds, grids, ends };

    let size = nl * nn;
    let rooms = kinds
        .iter()
        .map(|a| {
            let to = |b: &RouteOptions| {
                let pair = a.class.as_deref().zip(b.class.as_deref()).and_then(|(a, b)| board.class_gap(a, b));
                let c = pair.unwrap_or_else(|| board.rules.min_clearance.max(a.clearance.unwrap_or(0.0)).max(b.clearance.unwrap_or(0.0)));
                let near = |x: f64, y: f64| (x + y) / 2.0 + c;
                let (tt, more) = (near(a.track_width, b.track_width), 0.003);
                Room {
                    // (exactly the rule apart is far enough for two lines on the grid)
                    tt: disc(tt - 1e-4, g, 0.0),
                    tt_mid: disc(tt + more, g, 0.5),
                    tt_off: disc(tt + g / 2.0, g, 0.0),
                    tv: disc(near(a.track_width, b.via_diameter) + more, g, 0.0),
                    vt: disc(near(a.via_diameter, b.track_width) + more, g, 0.0),
                    vv: disc(near(a.via_diameter, b.via_diameter) + more, g, 0.0),
                }
            };
            kinds.iter().map(to).collect()
        })
        .collect();
    let tables = kinds.iter().map(|_| Table { trk: vec![0; size], via: vec![0; size], seen_t: vec![0; size], seen_v: vec![0; size] }).collect();
    let mut field = Field { nx, nn, nl, tables, rooms, past: vec![0.0; size], tick: 0 };
    let mut search = Search { cost: vec![0.0; size], from: vec![0; size], stamp: vec![0; size], goal: vec![0; size], goal_of: vec![0; size], tick: 0 };

    let mut price = how.first;
    let mut again: Vec<usize> = (0..jobs.len()).collect();
    for round in 0..how.rounds {
        for &i in &again {
            if stop() {
                return out;
            }
            let old = std::mem::take(&mut jobs[i].legs);
            field.stamp(&old, false);
            let legs = route_net(&set, &field, &mut search, &mut jobs[i], price, how.trust);
            field.stamp(&legs, true);
            jobs[i].legs = legs;
        }
        let mut hot: Vec<usize> = vec![];
        let mut marks: Vec<usize> = vec![];
        for (i, j) in jobs.iter().enumerate() {
            if field.contested(&j.legs, |s| marks.push(s)) > 0 {
                hot.push(i);
            }
        }
        out.rounds = round + 1;
        out.contested.push(hot.len());
        if hot.is_empty() || start.elapsed() > how.budget {
            break;
        }
        for s in marks {
            field.past[s] += how.history;
        }
        price = (price * how.grow).min(how.most);
        again = hot;
    }
    // what is still contested: the net in the most trouble off, until no two want one place
    while let Some((_, i)) = jobs.iter().enumerate().map(|(i, j)| (field.contested(&j.legs, |_| {}), i)).max().filter(|w| w.0 > 0) {
        let legs = std::mem::take(&mut jobs[i].legs);
        field.stamp(&legs, false);
        out.dropped += 1;
    }
    // onto the board, piece by piece, as far as the rules let them
    for leg in jobs.iter().flat_map(|j| &j.legs) {
        let (tracks, vias) = draw(&set, board, leg);
        let (t0, v0) = (board.tracks.len(), board.vias.len());
        let mut trial = board.clone();
        trial.tracks.extend(tracks);
        trial.vias.extend(vias);
        if violations_of_added(&trial, t0, v0, &connectivity(&trial)) > 0 {
            out.refused += 1;
        } else {
            *board = trial;
        }
    }
    out.seconds = start.elapsed().as_secs_f64();
    out
}

/// A tree over the terminals of a net: from the copper joined so far to the nearest terminal, again and again.
fn route_net(set: &Setting, field: &Field, se: &mut Search, job: &mut Job, price: f32, trust: f32) -> Vec<Leg> {
    let state = |e: &EndCell| (e.l * field.nn + e.j * field.nx + e.i) as u32;
    let mut left: Vec<usize> = (1..job.terminals.len()).collect();
    let mut joined: Vec<usize> = job.terminals[0].clone();
    let mut legs: Vec<Leg> = vec![];
    let ways = ways(job.kind);
    while !left.is_empty() {
        let mut made = None;
        for (w, &(kind, lead)) in ways.iter().enumerate() {
            let look: Vec<usize> = left.iter().copied().filter(|t| !job.dead.contains(&(w, *t))).collect();
            if look.is_empty() {
                continue;
            }
            let ends = &set.ends[kind][usize::from(!lead)];
            se.tick += 1;
            let mut goals: Vec<(usize, EndCell)> = vec![];
            for p in look.iter().flat_map(|t| &job.terminals[*t]) {
                for e in &ends[*p] {
                    let s = state(e) as usize;
                    (se.goal[s], se.goal_of[s]) = (se.tick, goals.len() as u32);
                    goals.push((*p, *e));
                }
            }
            // from the net's tracks for nothing, from its pads for the way out
            let mut starts: Vec<(u32, f32)> = legs.iter().flat_map(|l| l.path.iter().map(|s| (*s, 0.0))).collect();
            let pads: Vec<(usize, EndCell)> = joined.iter().flat_map(|p| ends[*p].iter().map(move |e| (*p, *e))).collect();
            starts.extend(pads.iter().map(|(_, e)| (state(e), e.cost / set.grids[0].g as f32)));
            let Some(path) = find(set, kind, field, se, &starts, &goals, job.net, price, trust) else {
                job.dead.extend(look.iter().map(|t| (w, *t)));
                continue;
            };
            let (first, last) = (path[0], path[path.len() - 1]);
            let on_track = legs.iter().any(|l| l.path.contains(&first));
            let from = if on_track { None } else { pads.into_iter().find(|(_, e)| state(e) == first) };
            let to = goals[se.goal_of[last as usize] as usize];
            made = Some(Leg { leads: from.iter().chain([&to]).flat_map(|(_, e)| lead_states(&set.grids[kind], e)).collect(), path, kind, from, to });
            break;
        }
        let Some(leg) = made else { break };
        let Some(k) = left.iter().position(|t| job.terminals[*t].contains(&leg.to.0)) else { break };
        joined.extend(&job.terminals[left.swap_remove(k)]);
        legs.push(leg);
    }
    legs
}

/// The states under a pad's straight lead, and whether it runs beside the grid's line.
fn lead_states(grid: &Grid, e: &EndCell) -> Vec<(u32, bool)> {
    let Some((foot, end)) = e.lead else { return vec![] };
    let n = (foot.dist(end) / grid.g).ceil().max(1.0) as usize;
    let mut v: Vec<(u32, bool)> = (0..=n)
        .map(|k| {
            let t = k as f64 / n as f64;
            let p = Point::new(foot.x + (end.x - foot.x) * t, foot.y + (end.y - foot.y) * t);
            let (i, j) = grid_cell(grid, p);
            let q = grid.pos(i, j);
            // (how far the line stands off the cells: across it)
            let off = if (end.x - foot.x).abs() > (end.y - foot.y).abs() { q.y - p.y } else { q.x - p.x };
            ((e.l * grid.nx * grid.ny + j * grid.nx + i) as u32, off.abs() > 1e-6)
        })
        .collect();
    v.dedup();
    v
}

#[allow(clippy::too_many_arguments)]
fn find(set: &Setting, kind: usize, field: &Field, se: &mut Search, starts: &[(u32, f32)], goals: &[(usize, EndCell)], net: i32, price: f32, trust: f32) -> Option<Vec<u32>> {
    let (grid, opt, table) = (&set.grids[kind], &set.kinds[kind], &field.tables[kind]);
    let (nx, ny, nn, nl) = (grid.nx, grid.ny, field.nn, field.nl);
    let tick = se.tick;
    let bb = goals.iter().fold((usize::MAX, usize::MAX, 0, 0), |b, (_, e)| (e.i.min(b.0), e.j.min(b.1), e.i.max(b.2), e.j.max(b.3)));
    let least = grid.layer_cost.iter().copied().fold(f32::MAX, f32::min) * trust;
    let guess = |s: usize| {
        let (x, y) = (s % nn % nx, s % nn / nx);
        let dx = bb.0.saturating_sub(x).max(x.saturating_sub(bb.2)) as f32;
        let dy = bb.1.saturating_sub(y).max(y.saturating_sub(bb.3)) as f32;
        least * (dx.max(dy) + 0.41421 * dx.min(dy))
    };
    let mut heap: BinaryHeap<Node> = BinaryHeap::new();
    for (s, c) in starts {
        let k = *s as usize;
        if se.stamp[k] != tick || *c < se.cost[k] {
            (se.stamp[k], se.cost[k], se.from[k]) = (tick, *c, u32::MAX);
            heap.push(Node { f: c + guess(k), s: *s });
        }
    }
    let via_cost = (opt.via_cost / grid.g) as f32;
    let bend = opt.bend_cost as f32;
    while let Some(Node { f, s }) = heap.pop() {
        let k = s as usize;
        let here = se.cost[k];
        if f > here + guess(k) + 1e-3 {
            continue;
        }
        if se.goal[k] == tick {
            let mut path = vec![s];
            let mut at = s;
            while se.from[at as usize] != u32::MAX {
                at = se.from[at as usize];
                path.push(at);
            }
            path.reverse();
            return Some(path);
        }
        let (l, c) = (k / nn, k % nn);
        let (x, y) = ((c % nx) as i32, (c / nx) as i32);
        // the way it came, for the price of a bend
        let came = match se.from[k] {
            u32::MAX => None,
            p if p as usize / nn != l => None,
            p => DIRS.iter().position(|q| *q == (x - (p as usize % nn % nx) as i32, y - (p as usize % nn / nx) as i32)),
        };
        for (d, (dx, dy)) in DIRS.iter().enumerate() {
            let (i, j) = (x + dx, y + dy);
            if i < 0 || j < 0 || i >= nx as i32 || j >= ny as i32 {
                continue;
            }
            let c2 = j as usize * nx + i as usize;
            let n = l * nn + c2;
            if !passable(grid.trk[l][c2], net) {
                continue;
            }
            let turned = came.map_or(0, |e| {
                let t = (e as i32 - d as i32).rem_euclid(8);
                t.min(8 - t)
            });
            // (no turn sharper than a right angle: acid stays in it, `drc::acute_angle_checks`)
            if turned > 2 {
                continue;
            }
            let len = if d % 2 == 0 { 1.0 } else { std::f32::consts::SQRT_2 };
            let cost = here + len * grid.layer_cost[l] * (1.0 + field.past[n]) * (1.0 + price * table.trk[n] as f32) + bend * turned as f32;
            if se.stamp[n] != tick || cost < se.cost[n] - 1e-4 {
                (se.stamp[n], se.cost[n], se.from[n]) = (tick, cost, s);
                heap.push(Node { f: cost + guess(n), s: n as u32 });
            }
        }
        // (a via goes through every layer: the spot has to be free on all of them)
        if nl > 1 && !grid.no_via[c] && (0..nl).all(|q| passable(grid.via[q][c], net)) {
            let wanted: f32 = (0..nl).map(|q| table.via[q * nn + c] as f32).sum();
            let past: f32 = (0..nl).map(|q| field.past[q * nn + c]).fold(0.0, f32::max);
            let cost = here + via_cost * (1.0 + past) * (1.0 + price * wanted);
            for q in (0..nl).filter(|q| *q != l) {
                let n = q * nn + c;
                if passable(grid.trk[q][c], net) && (se.stamp[n] != tick || cost < se.cost[n] - 1e-4) {
                    (se.stamp[n], se.cost[n], se.from[n]) = (tick, cost, s);
                    heap.push(Node { f: cost + guess(n), s: n as u32 });
                }
            }
        }
    }
    None
}

/// The tracks and vias of a leg: straight runs as one track, and the leads out of the pads.
fn draw(set: &Setting, board: &Board, leg: &Leg) -> (Vec<Track>, Vec<Via>) {
    let (grid, opt) = (&set.grids[leg.kind], &set.kinds[leg.kind]);
    let nn = grid.nx * grid.ny;
    let at = |s: u32| (s as usize / nn, grid.pos(s as usize % nn % grid.nx, s as usize % nn / grid.nx));
    let (mut tracks, mut vias): (Vec<Track>, Vec<Via>) = (vec![], vec![]);
    let mut line = |l: usize, a: Point, b: Point| {
        if a.dist(b) > 1e-9 {
            tracks.push(Track { side: grid.side(l), a, b, width: opt.track_width });
        }
    };
    for (pad, s) in leg.from.iter().map(|p| (p, leg.path[0])).chain([(&leg.to, leg.path[leg.path.len() - 1])]) {
        let (l, p) = at(s);
        match pad.1.lead {
            Some((foot, end)) => {
                line(l, foot, end);
                line(l, end, p);
            }
            None => {
                let (mut a, rest) = tidy_entry(&board.pads[pad.0], p);
                for q in rest {
                    line(l, a, q);
                    a = q;
                }
            }
        }
    }
    let mut run = at(leg.path[0]);
    for k in 1..leg.path.len() {
        let (l, p) = at(leg.path[k]);
        let (l0, p0) = at(leg.path[k - 1]);
        if l != l0 {
            line(l0, run.1, p0);
            vias.push(Via { pos: p, diameter: opt.via_diameter, drill: opt.via_drill, net: String::new() });
            run = (l, p);
            continue;
        }
        let bends = leg.path.get(k + 1).is_none_or(|n| {
            let (m, q) = at(*n);
            m != l || ((q.x - p.x) - (p.x - p0.x)).abs() > 1e-9 || ((q.y - p.y) - (p.y - p0.y)).abs() > 1e-9
        });
        if bends {
            line(l, run.1, p);
            run = (l, p);
        }
    }
    (tracks, vias)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drc::check;
    use crate::ratsnest::ratsnest;

    fn pad(b: &mut Board, x: f64, y: f64, w: f64, h: f64, net: &str) {
        let mut p = Pad::new(Point::new(x, y), PadShape::Rect { w, h }, None, Side::Top);
        p.net = net.into();
        b.pads.push(p);
    }

    /// A wall down the middle with a gap one track wide, and room for one more over its end: A and B both want the gap.
    fn two_for_one_gap() -> Board {
        let mut b = Board::new("t", 16.0, 12.0);
        pad(&mut b, 8.0, 2.95, 1.0, 4.5, "W");
        pad(&mut b, 8.0, 8.4, 1.0, 4.6, "W");
        for (y, net) in [(5.0, "A"), (6.4, "B")] {
            pad(&mut b, 4.0, y, 0.8, 0.8, net);
            pad(&mut b, 12.0, y, 0.8, 0.8, net);
        }
        b
    }

    fn plain() -> RouteOptions {
        RouteOptions { no_vias: true, skip: vec!["W".into()], ..Default::default() }
    }

    #[test]
    fn one_net_gives_way_to_the_other() {
        let mut b = two_for_one_gap();
        let out = negotiate(&mut b, &plain(), &[], &Negotiation::default(), &|| false);
        assert!(out.contested[0] == 2 && out.contested.last() == Some(&0), "both want the gap at first: {out:?}");
        assert_eq!((out.dropped, out.refused), (0, 0), "{out:?}");
        assert!(ratsnest(&b).iter().all(|w| w.net == "W"), "{:?}", ratsnest(&b));
        assert!(check(&b).is_empty(), "{:?}", check(&b));
    }

    #[test]
    fn a_net_keeps_its_width_and_the_ones_left_out_are_left() {
        let mut b = two_for_one_gap();
        let own = [("A".to_string(), RouteOptions { track_width: 0.5, ..plain() })];
        let opt = RouteOptions { skip: vec!["W".into(), "B".into()], ..plain() };
        negotiate(&mut b, &opt, &own, &Negotiation::default(), &|| false);
        assert!(!b.tracks.is_empty() && b.tracks.iter().all(|t| t.width == 0.5), "{:?}", b.tracks);
        assert!(check(&b).is_empty() && ratsnest(&b).iter().any(|w| w.net == "B"));
        // too wide for any way: the plain width
        let mut b = two_for_one_gap();
        let own = [("A".to_string(), RouteOptions { track_width: 4.0, ..plain() })];
        negotiate(&mut b, &opt, &own, &Negotiation::default(), &|| false);
        assert!(ratsnest(&b).iter().all(|w| w.net != "A") && b.tracks.iter().all(|t| t.width == 0.25), "{:?}", b.tracks);
        // stopped before it began: the board as it was
        let mut b = two_for_one_gap();
        negotiate(&mut b, &opt, &[], &Negotiation::default(), &|| true);
        assert!(b.tracks.is_empty());
    }
}
