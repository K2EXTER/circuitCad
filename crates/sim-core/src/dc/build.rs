//! Turning a `Circuit` into the compiled form the solver works on.

use super::*;

pub(super) fn vcrit(nvt: f64, is: f64) -> f64 {
    nvt * (nvt / (std::f64::consts::SQRT_2 * is)).ln()
}

/// The nodes whose voltage ideal voltage sources fix by themselves: ground, and what a chain of them reaches from there.
fn held_nodes(c: &Circuit) -> Vec<bool> {
    let mut held = vec![false; c.names.len()];
    held[0] = true;
    loop {
        let mut more = false;
        for e in &c.elements {
            if let Element::VSource { p, n, .. } = e
                && held[*p] != held[*n]
            {
                (held[*p], held[*n]) = (true, true);
                more = true;
            }
        }
        if !more {
            return held;
        }
    }
}

pub(crate) fn compile(c: &Circuit) -> Compiled {
    let mut n_nodes = c.names.len();
    let mut n_br = 0;
    let mut n_slots = 0;
    let (mut n_caps, mut n_inds, mut n_seq) = (0, 0, 0);
    let mut seq_names: Vec<String> = vec![];
    let mut ce = vec![];
    let held = held_nodes(c);
    let mut b_exprs: Vec<(usize, &crate::expr::Expr)> = vec![];
    // branch unknowns are numbered after all node unknowns; node count is fixed after the loop,
    // so keep branch ordinals and offset them afterwards
    let mut internal = 0;
    for e in &c.elements {
        match e {
            Element::Diode { model, .. } if model.rs > 0.0 => internal += 1,
            Element::Bjt { model, .. } => internal += [model.rb, model.rc, model.re].iter().filter(|r| **r > 0.0).count(),
            _ => {}
        }
    }
    let total_nodes = n_nodes + internal;
    let br_base = total_nodes - 1;
    // the nodes something other than a digital cell touches (and the supplies of the cells): those stay analog
    let mut touched = vec![false; total_nodes + 1];
    touched[0] = true;
    for e in &c.elements {
        if let Element::Cell { sup, .. } = e {
            touched[sup.vss] = true;
            touched[sup.vcc] = true;
            continue;
        }
        for n in e.nodes() {
            if n < touched.len() {
                touched[n] = true;
            }
        }
    }
    let mut cells: Vec<DCell> = vec![];
    let mut n_cell_in = 0;
    for e in &c.elements {
        match e {
            Element::Resistor { name, a, b, r } => ce.push(Ce::R { name: name.clone(), a: *a, b: *b, g: 1.0 / r }),
            Element::Capacitor { name, a, b, c } => {
                ce.push(Ce::C { name: name.clone(), a: *a, b: *b, c: *c, idx: n_caps, held: held[*a] && held[*b] });
                n_caps += 1;
            }
            Element::ChargeCap { name, a, b, q } => {
                // two slots: the voltage across it (for the step-size control) and its charge (the state)
                ce.push(Ce::Cq { name: name.clone(), a: *a, b: *b, c: crate::expr::CExpr::empty(), idx: n_caps });
                n_caps += 2;
                b_exprs.push((ce.len() - 1, q));
            }
            Element::Inductor { name, a, b, l } => {
                let i0 = c.saturations.iter().find(|(n, _)| n == name).map_or(0.0, |(_, i)| *i);
                let curve = c.sat_curves.iter().find(|(n, _)| n == name).map(|(_, k)| std::sync::Arc::new(k.clone()));
                ce.push(Ce::L { name: name.clone(), p: *a, n: *b, l: *l, br: br_base + n_br, idx: n_inds, i0, curve });
                n_br += 1;
                n_inds += 1;
            }
            Element::VSource { name, p, n, wave, ac } => {
                ce.push(Ce::V { name: name.clone(), p: *p, n: *n, wave: wave.clone(), ac: *ac, br: br_base + n_br });
                n_br += 1;
            }
            Element::ISource { name, from, to, wave, ac } => ce.push(Ce::I { name: name.clone(), from: *from, to: *to, wave: wave.clone(), ac: *ac }),
            Element::Vcvs { name, p, n, cp, cn, gain } => {
                ce.push(Ce::E { name: name.clone(), p: *p, n: *n, cp: *cp, cn: *cn, gain: *gain, br: br_base + n_br });
                n_br += 1;
            }
            // coupled inductors are compiled after all the inductors are known (below)
            Element::Mutual { .. } => {}
            Element::Cell { name, kind, ins, out, outb, sup, table } => {
                ce.push(Ce::Cell { cell: cells.len() });
                cells.push(DCell { name: name.clone(), kind: *kind, ins: ins.clone(), slot0: n_cell_in, out: *out, outb: *outb, vss: sup.vss, vcc: sup.vcc, rout: sup.rout, vt: sup.vt, vh: sup.vh, set_low: sup.set_low, reset_low: sup.reset_low, tplh: sup.tplh, tphl: sup.tphl, tsu: sup.tsu, th: sup.th, tw: sup.tw, ten: sup.ten, tdis: sup.tdis, oe: sup.oe, oe_low: sup.oe_low, od: sup.od, table: table.clone() });
                // the output enable is one more input slot, after the others
                n_cell_in += ins.len() + usize::from(sup.oe.is_some());
            }
            Element::Seq { name, kind, ins, q, qb, levels } => {
                seq_names.push(name.clone());
                // one branch per used output; `usize::MAX` marks an output left unconnected
                let mut take = |node: usize| {
                    if node == 0 {
                        usize::MAX
                    } else {
                        n_br += 1;
                        br_base + n_br - 1
                    }
                };
                let (br_q, br_qb) = (take(*q), take(*qb));
                ce.push(Ce::Seq { kind: *kind, ins: ins.clone(), q: *q, qb: *qb, br_q, br_qb, idx: n_seq, lv: *levels });
                n_seq += 1;
            }
            Element::Vccs { name, p, n, cp, cn, gm } => {
                ce.push(Ce::G { name: name.clone(), p: *p, n: *n, cp: *cp, cn: *cn, gm: *gm })
            }
            Element::Diode { name, a, k, model } => {
                let ai = if model.rs > 0.0 {
                    n_nodes += 1;
                    n_nodes - 1
                } else {
                    *a
                };
                let nvt = model.n * VT;
                let cap = model.has_charge().then(|| {
                    n_caps += 1;
                    n_caps - 1
                });
                ce.push(Ce::D { name: name.clone(), a: *a, ai, k: *k, rs: model.rs, is: model.is, nvt, vcrit: vcrit(nvt, model.is), bv: model.bv, ibv: model.ibv, nbvt: model.nbv_vt(), slot: n_slots, dm: model.clone(), cap });
                n_slots += 1;
            }
            Element::Mosfet { name, d, g, s, model } => ce.push(Ce::M { name: name.clone(), d: *d, g: *g, s: *s, m: model.clone() }),
            Element::Switch { name, a, b, cp, cn, model } => ce.push(Ce::S { name: name.clone(), a: *a, b: *b, cp: *cp, cn: *cn, m: model.clone() }),
            Element::BSource { name, p, n, voltage, expr } => {
                let br = if *voltage {
                    n_br += 1;
                    br_base + n_br - 1
                } else {
                    0
                };
                ce.push(Ce::B { name: name.clone(), p: *p, n: *n, voltage: *voltage, br, c: crate::expr::CExpr::empty() });
                b_exprs.push((ce.len() - 1, expr));
            }
            Element::Bjt { name, c, b, e, model } => {
                let mut internal_node = |r: f64, outer: usize| {
                    if r > 0.0 {
                        n_nodes += 1;
                        n_nodes - 1
                    } else {
                        outer
                    }
                };
                let bi = internal_node(model.rb, *b);
                let ci = internal_node(model.rc, *c);
                let ei = internal_node(model.re, *e);
                // a transistor with charge storage gets two integrator slots: base-emitter, then base-collector
                let cap = model.has_charge().then(|| {
                    n_caps += 2;
                    n_caps - 2
                });
                ce.push(Ce::Q { name: name.clone(), c: *c, b: *b, bi, e: *e, ci, ei, m: model.clone(), slot: n_slots, cap });
                n_slots += 2;
            }
        }
    }
    // coupled inductors: the mutual inductance is k * sqrt(L1 L2) between the two branches
    for e in &c.elements {
        if let Element::Mutual { l1, l2, k, .. } = e {
            let find = |nm: &str| ce.iter().find_map(|x| match x {
                Ce::L { name, br, idx, l, .. } if name.eq_ignore_ascii_case(nm) => Some((*br, *idx, *l)),
                _ => None,
            });
            if let (Some((br1, idx1, la)), Some((br2, idx2, lb))) = (find(l1), find(l2)) {
                ce.push(Ce::K { br1, br2, idx1, idx2, m: k * (la * lb).sqrt() });
            }
        }
    }
    // currents of V sources, inductors, E sources and voltage-type B sources can be read by an expression
    let branch_of: Vec<(String, usize)> = ce
        .iter()
        .filter_map(|e| match e {
            Ce::V { name, br, .. } | Ce::L { name, br, .. } | Ce::E { name, br, .. } => Some((name.clone(), *br)),
            Ce::B { name, voltage: true, br, .. } => Some((name.clone(), *br)),
            _ => None,
        })
        .collect();
    for (at, expr) in b_exprs {
        let compiled = expr.compile(&|nm| branch_of.iter().find(|(n, _)| crate::expr::canon_branch(n) == crate::expr::canon_branch(nm)).map(|(_, b)| *b));
        if let Ce::B { c, .. } | Ce::Cq { c, .. } = &mut ce[at] {
            *c = compiled;
        }
    }
    let linear = !ce.iter().any(|e| matches!(e, Ce::D { .. } | Ce::Q { .. } | Ce::M { .. } | Ce::S { .. } | Ce::B { .. } | Ce::Cq { .. }) || matches!(e, Ce::L { i0, curve, .. } if *i0 > 0.0 || curve.is_some()));
    let has_b = ce.iter().any(|e| matches!(e, Ce::B { .. }));
    // the stored states start at 0, unless the circuit says otherwise (`Circuit::initial` holds 1 / 0 under the element's name)
    let seq_state = std::cell::RefCell::new(seq_names.iter().map(|n| c.initial.iter().find(|(m, _)| m == n).map_or(0.0, |(_, v)| if *v > 0.5 { 1.0 } else { 0.0 })).collect::<Vec<f64>>());
    let mut seeded = vec![];
    let seed = if c.nodesets.is_empty() {
        vec![]
    } else {
        let mut s = vec![0.0; n_nodes.saturating_sub(1)];
        seeded = vec![false; s.len()];
        for (name, volts) in &c.nodesets {
            if let Some(i) = c.names.iter().position(|n| n.eq_ignore_ascii_case(name)).filter(|i| *i > 0) {
                s[i - 1] = *volts;
                seeded[i - 1] = true;
            }
        }
        s
    };
    // digital nets: nodes only cells touch
    let mut dnets = DigNets { digital: vec![false; total_nodes + 1], fanout: vec![vec![]; total_nodes + 1], driver: vec![None; total_nodes + 1], drivers: vec![vec![]; total_nodes + 1], simple: vec![false; total_nodes + 1] };
    for cell in &cells {
        for &n in cell.ins.iter().chain([&cell.out, &cell.outb]).chain(cell.oe.iter()) {
            if n != 0 && !touched[n] {
                dnets.digital[n] = true;
            }
        }
    }
    for (ci, cell) in cells.iter().enumerate() {
        for &n in cell.ins.iter().chain(cell.oe.iter()) {
            if n != 0 && dnets.digital[n] && !dnets.fanout[n].contains(&ci) {
                dnets.fanout[n].push(ci);
            }
        }
        for (n, inv) in [(cell.out, false), (cell.outb, true)] {
            if n != 0 && dnets.digital[n] {
                if dnets.driver[n].is_none() {
                    dnets.driver[n] = Some((ci, inv));
                }
                dnets.drivers[n].push((ci, inv));
            }
        }
    }
    // a net with one driver that is always on and never open-drain is the plain case (the value of the net is the output)
    for n in 0..dnets.drivers.len() {
        if let [(ci, _)] = dnets.drivers[n][..] {
            dnets.simple[n] = cells[ci].oe.is_none() && !cells[ci].od;
        }
    }
    // the cells that share a supply, the ones that read an analog node, the outputs that sit on one
    let mut groups: Vec<(usize, usize)> = vec![];
    let mut cell_group = vec![];
    for cell in &cells {
        let key = (cell.vss, cell.vcc);
        let g = groups.iter().position(|k| *k == key).unwrap_or_else(|| {
            groups.push(key);
            groups.len() - 1
        });
        cell_group.push(g);
    }
    let analog_cells: Vec<usize> = cells.iter().enumerate().filter(|(_, c)| c.ins.iter().chain(c.oe.iter()).any(|&n| n != 0 && !dnets.digital[n])).map(|(i, _)| i).collect();
    let analog_out: Vec<bool> = cells.iter().map(|c| (c.out != 0 && !dnets.digital[c.out]) || (c.outb != 0 && !dnets.digital[c.outb])).collect();
    let analog_out_cells: Vec<usize> = analog_out.iter().enumerate().filter(|(_, b)| **b).map(|(i, _)| i).collect();
    let dstat = DigStatic { groups, cell_group, analog_cells, analog_out, analog_out_cells };
    let dig = std::cell::RefCell::new(Dig {
        ram: Default::default(),
        lv: vec![false; total_nodes + 1],
        seen: vec![false; n_cell_in],
        afrac: vec![0.0; n_cell_in],
        st: cells.iter().map(|k| c.initial.iter().find(|(m, _)| *m == k.name).is_some_and(|(_, v)| *v > 0.5)).collect(),
        q: vec![false; cells.len()],
        gsup: vec![(0.0, 0.0); dstat.groups.len()],
        started: false,
        queued: vec![],
        done_first: vec![false; cells.len()],
        pend: vec![None; cells.len()],
        en: vec![true; cells.len()],
        pending_en: vec![],
        bus_state: vec![0; total_nodes + 1],
        bus: vec![],
        epoch: 0,
        pend_due: vec![0.0; cells.len()],
        ver: vec![0; cells.len()],
        heap: Default::default(),
        last_change: vec![-1e30; n_cell_in],
        last_edge: vec![-1e30; cells.len()],
        last_rise: vec![-1e30; cells.len()],
        en_pend: vec![None; cells.len()],
        en_due: vec![0.0; cells.len()],
        en_ver: vec![0; cells.len()],
        last_fall: vec![-1e30; cells.len()],
        viol: vec![],
        tightest: None,
        coin: 0,
        meta: vec![0.0; cells.len()],
        seq: 0,
        t_prev: 0.0,
    });
    // the guesses of the user for digital nets: where their latches start
    let dig_seeds: Vec<(usize, f64)> = c.nodesets.iter().filter_map(|(name, volts)| c.names.iter().position(|n| n.eq_ignore_ascii_case(name)).filter(|i| *i > 0 && dnets.digital[*i]).map(|i| (i, *volts))).collect();
    Compiled { cells, dnets, dstat, dig, dig_seeds, seed, seeded, seq_state, seq_names, node_names: c.names.clone(), n_caps, n_inds, n_nodes, n_unknowns: br_base + n_br, n_slots, linear, has_b, cache: Default::default(), plan: Default::default(), rows_spare: Default::default(), factor_spare: Default::default(), stamp_plan: Default::default(), log_spare: Default::default(), gmin_stall: Default::default(), start: None, ce }
}

pub(crate) fn v(x: &[f64], node: usize) -> f64 {
    if node == 0 { 0.0 } else { x[node - 1] }
}
