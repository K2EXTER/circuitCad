//! What goes wrong in the oven (or on the hot plate): a via in a solder pad drinks the solder, and a small chip whose two pads warm up at
//! different speeds is pulled upright by the one that melts first (tombstoning). The fab makes such a board without a word.

use super::*;
use crate::zonefill::{zone_fill, FillShape};

/// The part of a solder print that is metal (the rest is flux and goes away).
const PASTE_METAL: f64 = 0.5;
/// Holes that can take less than this part of a pad's solder are let pass (a big tab with one via).
const VIA_SHARE: f64 = 0.15;

/// Vias whose hole opens into a surface-mount pad that gets solder. Heat pads are left out: there the vias belong
/// (`thermal_via_checks` asks for them).
pub fn via_in_pad_checks(board: &Board) -> Vec<Violation> {
    let heat: Vec<usize> = heat_pads(board).into_iter().map(|h| h.0).collect();
    let (stencil, thick) = (board.rules.stencil_thickness, board.thickness_mm());
    let mut out = vec![];
    for (i, p) in board.pads.iter().enumerate() {
        if p.drill.is_some() || p.refdes.is_empty() || p.mask_open != 0.0 || heat.contains(&i) || board.is_unfitted(&p.refdes) {
            continue;
        }
        let geo = shape_geo(p.pos, p.shape);
        let on: Vec<&Via> = board.vias.iter().filter(|x| geo.dist_to(x.pos) < x.drill / 2.0 - 1e-6).collect();
        let Some(first) = on.first() else { continue };
        let solder = p.shape.area() * stencil * PASTE_METAL;
        let share = on.iter().map(|x| std::f64::consts::PI * (x.drill / 2.0).powi(2) * thick).sum::<f64>() / solder.max(1e-9);
        if share < VIA_SHARE {
            continue;
        }
        let much = if share >= 1.0 { "このパッドのはんだが全部入る大きさです".to_string() } else { format!("このパッドのはんだの {:.0}% が入る大きさです", share * 100.0) };
        out.push(v(
            format!("{}.{} のパッドの中にビアの穴が {} 個あります。リフロー (オーブンやホットプレート) では、溶けたはんだが穴に吸われて、付かない足ができます ({much})。ビアをパッドの外へ出して、細い配線でつなぎましょう。穴を樹脂で埋めて銅でふたをする加工 (有料) を頼むなら、このままで構いません", p.refdes, p.pin, on.len()),
            first.pos,
        ));
    }
    out
}

/// Chips with their pads at most this far apart (mm, centre to centre) are light enough to be pulled up: 0805 and smaller.
const SMALL_CHIP: f64 = 2.3;
/// Copper over this part of a pad's edge draws its heat away; the other pad must have less than half as much for a finding.
const HEAVY_EDGE: f64 = 0.5;

/// How much of the edge of pad `i` carries copper away from it (0 to 1): points just outside the edge that lie on a track, a via or a
/// pour of the pad's net.
fn edge_covered(board: &Board, i: usize, fills: &[(Side, &str, Vec<FillShape>)]) -> f64 {
    const OUT: f64 = 0.08;
    const POINTS: usize = 72;
    let p = &board.pads[i];
    let grown = p.shape.grown(OUT);
    let (w, h) = grown.size();
    let far = w.hypot(h);
    let on = |q: Point| {
        board.tracks.iter().any(|t| t.side == p.side && point_seg(q, t.a, t.b) <= t.width / 2.0)
            || board.vias.iter().any(|x| x.pos.dist(q) <= x.diameter / 2.0)
            || fills.iter().filter(|(s, n, _)| *s == p.side && *n == p.net).any(|(_, _, f)| f.iter().any(|s| inside_polygon(&s.outer, q) && !s.holes.iter().any(|h| inside_polygon(h, q))))
    };
    // the edge by rays from the middle, each weighted by the edge it stands for (its distance)
    let (mut hit, mut all) = (0.0, 0.0);
    for k in 0..POINTS {
        let a = (k as f64 + 0.5) / POINTS as f64 * std::f64::consts::TAU;
        let (dx, dy) = (a.cos(), a.sin());
        let (mut lo, mut hi) = (0.0, far);
        for _ in 0..24 {
            let mid = (lo + hi) / 2.0;
            if grown.contains(dx * mid, dy * mid, 0.0) { lo = mid } else { hi = mid }
        }
        all += lo;
        if on(Point::new(p.pos.x + dx * lo, p.pos.y + dy * lo)) {
            hit += lo;
        }
    }
    hit / all.max(1e-9)
}

/// The small two-pad chips: the part and its two pads (places in `Board::pads`).
pub(crate) fn small_chips(board: &Board) -> Vec<(&Part, usize, usize)> {
    let mut pads: HashMap<&str, Vec<usize>> = HashMap::new();
    for (i, p) in board.pads.iter().enumerate().filter(|(_, p)| !p.refdes.is_empty()) {
        pads.entry(&p.refdes).or_default().push(i);
    }
    board
        .parts
        .iter()
        .filter_map(|q| {
            let [a, b] = pads.get(q.refdes.as_str())?[..] else { return None };
            let (p, r) = (&board.pads[a], &board.pads[b]);
            (p.drill.is_none() && r.drill.is_none() && p.net != r.net && p.pos.dist(r.pos) <= SMALL_CHIP).then_some((q, a, b))
        })
        .collect()
}

/// Small two-pad chips with one pad deep in copper and the other on a thin track.
pub fn tombstone_checks(board: &Board) -> Vec<Violation> {
    let small: Vec<(&Part, usize, usize)> = small_chips(board).into_iter().filter(|q| !board.is_unfitted(&q.0.refdes)).collect();
    if small.is_empty() {
        return vec![];
    }
    let conn = connectivity(board);
    let filled = crate::par::par_map(&board.zones, |z| zone_fill(board, z, &conn));
    let fills: Vec<(Side, &str, Vec<FillShape>)> = board.zones.iter().zip(filled).map(|(z, f)| (z.side, z.net.as_str(), f)).collect();
    let mut out = vec![];
    for (q, a, b) in small {
        let (ca, cb) = (edge_covered(board, a, &fills), edge_covered(board, b, &fills));
        let (heavy, light, much, little) = if ca >= cb { (a, b, ca, cb) } else { (b, a, cb, ca) };
        // (a pad with nothing on it yet says nothing: the board is not routed)
        if much < HEAVY_EDGE || little > much / 2.0 || little <= 0.0 {
            continue;
        }
        let (h, l) = (&board.pads[heavy], &board.pads[light]);
        // (a pour that could tie the pad with spokes, or a track as wide as the pad)
        let pour = board.zones.iter().zip(&fills).any(|(z, f)| !z.thermal_small && f.0 == h.side && f.1 == h.net && f.2.iter().any(|s| inside_polygon(&s.outer, h.pos)));
        let fix = if pour { "ベタの「小さなチップも細い足でつなぐ」を入れると、こちらも細い足でつながり、両側がそろいます" } else { "パッドのそばだけ配線を細くするか、両側の銅の量をそろえましょう" };
        out.push(v(
            format!(
                "{} は、片方のパッドだけが大きな銅につながっています ({} 側はふちの {:.0}%、{} 側は {:.0}%)。リフローでは、細い側のはんだが先に溶けて、部品を引っぱって立たせることがあります (部品立ち)。手はんだでも、{} 側は熱が逃げて付きにくくなります。{fix}",
                q.refdes, h.net, much * 100.0, l.net, little * 100.0, h.net
            ),
            h.pos,
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chip() -> Board {
        let mut b = Board::new("t", 40.0, 30.0);
        b.set_part(Part { refdes: "C1".into(), value: "100n".into(), footprint: "C_0603".into(), pos: Point::new(20.0, 15.0), rot: 0, side: Side::Top }).unwrap();
        for (p, net) in b.pads.iter_mut().zip(["SIG", "GND"]) {
            p.net = net.into();
        }
        b
    }

    #[test]
    fn a_via_in_a_solder_pad_is_found_and_one_beside_it_or_in_a_heat_pad_is_not() {
        let mut b = chip();
        let at = b.pads[1].pos;
        b.vias.push(Via { pos: at, diameter: 0.6, drill: 0.3, net: "GND".into() });
        let list = via_in_pad_checks(&b);
        assert!(list.len() == 1 && list[0].message.contains("C1.2"), "{list:?}");
        b.vias[0].pos.x += 1.0;
        assert!(via_in_pad_checks(&b).is_empty());
        // the exposed pad of a chip with four small pads
        let mut b = Board::new("t", 40.0, 30.0);
        for (k, (x, y, s)) in [(-3.0, 0.0, 0.5), (3.0, 0.0, 0.5), (0.0, 3.0, 0.5), (0.0, 0.0, 3.0)].into_iter().enumerate() {
            let mut p = Pad::new(Point::new(20.0 + x, 15.0 + y), PadShape::Rect { w: s, h: s }, None, Side::Top);
            (p.refdes, p.pin) = ("U1".into(), (k + 1).to_string());
            b.pads.push(p);
        }
        b.vias.push(Via { pos: Point::new(20.0, 15.0), diameter: 0.6, drill: 0.3, net: String::new() });
        assert!(via_in_pad_checks(&b).is_empty());
    }

    #[test]
    fn a_small_chip_with_one_pad_deep_in_a_pour_may_stand_up() {
        let mut b = chip();
        let (sig, gnd) = (b.pads[0].pos, b.pads[1].pos);
        b.zones.push(Zone::new("GND", Side::Top, vec![Point::new(1.0, 1.0), Point::new(39.0, 1.0), Point::new(39.0, 29.0), Point::new(1.0, 29.0)]));
        assert!(tombstone_checks(&b).is_empty(), "the other pad has no track yet");
        b.tracks.push(Track { side: Side::Top, a: sig, b: Point::new(sig.x - 5.0, sig.y), width: 0.25 });
        assert!(tombstone_checks(&b).is_empty(), "a new pour ties the pad with spokes");
        let fill = zone_fill(&b, &b.zones[0], &connectivity(&b));
        assert!(fill.len() == 1 && inside_polygon(&fill[0].outer, gnd) && !fill[0].holes.iter().any(|h| inside_polygon(h, gnd)), "and the pad is still joined");
        b.zones[0].thermal_small = false;
        let list = tombstone_checks(&b);
        assert!(list.len() == 1 && list[0].at == gnd && list[0].message.contains("C1"), "{list:?}");
        // tied by a thin track, with the pour kept off: even
        b.zones.clear();
        b.tracks.push(Track { side: Side::Top, a: gnd, b: Point::new(gnd.x + 5.0, gnd.y), width: 0.3 });
        assert!(tombstone_checks(&b).is_empty());
    }
}
