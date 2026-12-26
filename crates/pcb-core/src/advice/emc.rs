//! The noise checks: the way back of a fast signal (a via with no ground via beside it, a track over a gap in the plane or along its
//! edge), the protection behind what it protects, a foreign track under a crystal, a switching node with a large pour.

use super::*;
use crate::drc::{connectivity, is_ground_net, is_negative_supply_net, is_supply_net, Connectivity};
use crate::model::{Role, Side};
use std::collections::BTreeMap;

/// A ground via this near (mm) to a signal's via lets the return change layers beside it.
const RETURN_MM: f64 = 3.0;
/// Closer than this (mm) to the edge of the plane, the field reaches round it.
const EDGE_MM: f64 = 1.0;
/// A stretch shorter than this along the edge (mm) is left alone.
const RUN_MM: f64 = 5.0;
/// A cut in the plane that reaches less far than this (mm) to one side of the track: the return goes round its end. Tracks that cross on
/// a board of two layers make such short cuts everywhere.
const CUT_MM: f64 = 6.0;
/// The samples along a track (mm).
const STEP: f64 = 0.4;
/// A protection farther than this (mm) from the connector's pin.
const ENTRY_MM: f64 = 15.0;
/// More copper than this (mm²) on a switching node.
const NODE_MM2: f64 = 60.0;

const LONG: &str = "立ち上がりに対して長い配線";

/// The nets whose edges are fast, by their class, their length against their edge (`tline`) or their name, and what says so.
/// (`LONG`: only its length says so, with a rise time that is a guess; its class or name does not.)
fn fast_nets(board: &Board) -> BTreeMap<String, &'static str> {
    let mut out = BTreeMap::new();
    let long: Vec<String> = crate::tline::long_lines(board).into_iter().map(|l| l.net).collect();
    let mut nets: Vec<&str> = board.pads.iter().map(|p| p.net.as_str()).filter(|n| !n.is_empty()).collect();
    nets.sort_unstable();
    nets.dedup();
    for n in nets {
        if is_ground_net(n) || is_supply_net(n) || is_negative_supply_net(n) {
            continue;
        }
        let class = board.class_of(n);
        let why = if class.is_some_and(|c| c.role == Role::Switching) || switching_name(n) {
            "スイッチングするネット"
        } else if class.is_some_and(|c| c.rise_ns.is_some_and(|r| r > 0.0 && r <= 5.0)) {
            "立ち上がりが速いと決めたネット"
        } else if clock_name(n) {
            "クロックや速い通信の名前のネット"
        } else if long.iter().any(|l| l == n) {
            LONG
        } else {
            continue;
        };
        out.insert(n.to_string(), why);
    }
    out
}

fn words(net: &str) -> Vec<String> {
    net.to_ascii_uppercase().split(|c: char| !(c.is_ascii_alphabetic() || c == '+' || c == '-')).filter(|w| !w.is_empty()).map(str::to_string).collect()
}

fn clock_name(net: &str) -> bool {
    words(net).iter().any(|w| matches!(w.as_str(), "CLK" | "CLOCK" | "SCK" | "SCLK" | "MCLK" | "BCLK" | "HCLK" | "MOSI" | "MISO" | "D+" | "D-" | "DP" | "DM"))
}

fn switching_name(net: &str) -> bool {
    matches!(words(net).as_slice(), [w] if matches!(w.as_str(), "SW" | "LX" | "PHASE"))
}

pub(super) fn check(board: &Board) -> Vec<Advice> {
    let conn = connectivity(board);
    // the poured copper: (layer, net, shapes)
    let fills = crate::zonefill::merged_fills(board, &conn);
    let fast = fast_nets(board);
    let mut out = via_return(board, &conn, &fast);
    out.extend(planes(board, &conn, &fills, &fast));
    out.extend(protection(board));
    out.extend(crystals(board, &conn, &fills));
    out.extend(switching_area(board, &fills));
    out
}

fn say(kind: &'static str, what: String, why: &'static str, fix: &'static str, at: Point) -> Advice {
    Advice { topic: Topic::Emc, kind, what, why, fix, at }
}

/// Vias where a fast signal changes layers with ground on two layers and no ground via near.
fn via_return(board: &Board, conn: &Connectivity, fast: &BTreeMap<String, &'static str>) -> Vec<Advice> {
    let mut ground_layers: Vec<Side> = board.zones.iter().filter(|z| is_ground_net(&z.net)).map(|z| z.side).collect();
    ground_layers.sort_by_key(|s| s.key());
    ground_layers.dedup();
    if ground_layers.len() < 2 {
        return vec![];
    }
    let mut ways: Vec<Point> = board.vias.iter().enumerate().filter(|(i, _)| conn.via_net(*i).is_some_and(is_ground_net)).map(|(_, v)| v.pos).collect();
    ways.extend(board.pads.iter().filter(|p| p.drill.is_some() && is_ground_net(&p.net)).map(|p| p.pos));
    // per net: the via farthest from a ground via, and how many there are
    let mut worst: BTreeMap<&str, (f64, usize, Point)> = BTreeMap::new();
    for (i, via) in board.vias.iter().enumerate() {
        let Some(net) = conn.via_net(i).filter(|n| fast.get(*n).is_some_and(|w| *w != LONG)) else { continue };
        let mut sides: Vec<Side> = vec![];
        for t in board.tracks.iter().filter(|t| t.a.dist(via.pos).min(t.b.dist(via.pos)) < via.diameter / 2.0) {
            if !sides.contains(&t.side) {
                sides.push(t.side);
            }
        }
        if sides.len() < 2 {
            continue;
        }
        let near = ways.iter().map(|p| p.dist(via.pos)).fold(f64::INFINITY, f64::min);
        if near > RETURN_MM {
            let w = worst.entry(net).or_insert((0.0, 0, via.pos));
            w.1 += 1;
            if near > w.0 {
                (w.0, w.2) = (near, via.pos);
            }
        }
    }
    let tell = |(net, (near, n, at)): (&str, (f64, usize, Point))| {
        let far = if near.is_finite() { format!("いちばん近い GND のビアまで {near:.1} mm") } else { "GND のビアがありません".into() };
        let more = if n > 1 { format!(" (ほかに {} か所)", n - 1) } else { String::new() };
        say(
            "via_return",
            format!("{net} ({}) が、ビアで層を変えています。{far}{more}", fast[net]),
            "速い信号の帰りの電流は、配線のすぐ下のベタを流れます。信号だけが層を変えると、帰りの電流は遠くのビアまで回り道をし、その輪がアンテナになります",
            "信号のビアのすぐ横 (3 mm 以内) に、GND のビアを 1 つ置きます",
            at,
        )
    };
    worst.into_iter().map(tell).collect()
}

/// Fast tracks over a gap in the plane they run on, and along its edge.
fn planes(board: &Board, conn: &Connectivity, fills: &[(Side, String, Vec<FillShape>)], fast: &BTreeMap<String, &'static str>) -> Vec<Advice> {
    let layers = board.copper_layers();
    let place = |s: Side| layers.iter().position(|l| *l == s).unwrap_or(0);
    let mut out: Vec<Advice> = vec![];
    // per net: the longest run along an edge
    let mut edges: BTreeMap<&str, (f64, Point)> = BTreeMap::new();
    for (i, t) in board.tracks.iter().enumerate() {
        let Some((net, why)) = conn.track_net(i).and_then(|n| fast.get_key_value(n)).map(|(n, w)| (n.as_str(), *w)) else { continue };
        let len = t.a.dist(t.b);
        if len < STEP {
            continue;
        }
        let m = (len / STEP).ceil() as usize;
        let at = |k: f64| Point::new(t.a.x + (t.b.x - t.a.x) * k, t.a.y + (t.b.y - t.a.y) * k);
        // the plane: the nearest other layer that has copper of another net under some of the track
        let mut best: Option<(usize, Vec<bool>, Vec<&FillShape>)> = None;
        for l in layers.iter().filter(|l| **l != t.side) {
            let shapes: Vec<&FillShape> = fills.iter().filter(|(s, n, _)| s == l && n != net).flat_map(|f| f.2.iter()).collect();
            let d = place(*l).abs_diff(place(t.side));
            if shapes.is_empty() || best.as_ref().is_some_and(|b| b.0 <= d) {
                continue;
            }
            let cov: Vec<bool> = (0..=m).map(|k| shapes.iter().any(|s| covered(std::slice::from_ref(*s), at(k as f64 / m as f64)))).collect();
            if cov.iter().any(|c| *c) {
                best = Some((d, cov, shapes));
            }
        }
        let Some((_, cov, shapes)) = best else { continue };
        let (first, last) = (cov.iter().position(|c| *c).unwrap_or(0), cov.iter().rposition(|c| *c).unwrap_or(m));
        let mut k = first;
        while k < last {
            if cov[k] {
                k += 1;
                continue;
            }
            let from = k;
            while k < last && !cov[k] {
                k += 1;
            }
            let gap = (k - from) as f64 * len / m as f64;
            // how far the cut goes on to each side of the track
            let mid = at((from + k - 1) as f64 / 2.0 / m as f64);
            let reach = |sign: f64| {
                let (ux, uy) = (-(t.b.y - t.a.y) / len * sign, (t.b.x - t.a.x) / len * sign);
                (1..100).map(|n| n as f64 * STEP).find(|d| shapes.iter().any(|s| covered(std::slice::from_ref(*s), Point::new(mid.x + ux * d, mid.y + uy * d)))).unwrap_or(100.0 * STEP)
            };
            let round = reach(1.0).min(reach(-1.0));
            if round >= CUT_MM {
                out.push(say(
                    "slit",
                    format!("{net} ({why}) の配線が、ベタの切れ目 (幅 約 {gap:.1} mm) をまたいでいます。帰りの電流の回り道は、片道でも {round:.0} mm ほど"),
                    "帰りの電流は、配線の真下のベタを流れます。切れ目があると、そこを大きく回り道し、その輪がノイズを出し、まわりの雑音も拾います",
                    "配線を切れ目の無い所に移すか、切れ目を作っている裏の配線を短くしてベタをつなぎます。基板の「ノイズの地図」で、回り道の長さを見られます",
                    mid,
                ));
            }
        }
        // the plane is under the track but ends beside it
        let (nx, ny) = (-(t.b.y - t.a.y) / len * EDGE_MM, (t.b.x - t.a.x) / len * EDGE_MM);
        let on = |p: Point| shapes.iter().any(|s| covered(std::slice::from_ref(*s), p));
        let beside = (0..=m).filter(|k| cov[*k]).filter(|k| {
            let p = at(*k as f64 / m as f64);
            !on(Point::new(p.x + nx, p.y + ny)) || !on(Point::new(p.x - nx, p.y - ny))
        });
        let run = beside.count() as f64 * len / (m + 1) as f64;
        let e = edges.entry(net).or_insert((0.0, at(0.5)));
        if run > 0.0 {
            // (the point is of the longest piece)
            if run > e.0 {
                e.1 = at(0.5);
            }
            e.0 += run;
        }
    }
    for (net, (run, at)) in edges.into_iter().filter(|(n, e)| e.0 >= RUN_MM && fast[*n] != LONG) {
        out.push(say(
            "plane_edge",
            format!("{net} ({}) の配線が、ベタの端から {EDGE_MM} mm 以内を {run:.0} mm 走っています", fast[net]),
            "ベタの端では、配線の電界と磁界がベタの外へ回り込み、基板の端から外に出やすくなります",
            "配線をベタの内側に 1 mm 以上入れるか、ベタを広げます。基板の端に沿わせるなら、端に GND のビアを並べます",
            at,
        ));
    }
    out
}

/// A part that keeps surges out (a TVS, an ESD array).
fn is_protection(p: &Part) -> bool {
    let text = format!("{} {}", p.value, p.footprint).to_ascii_uppercase();
    p.refdes.to_ascii_uppercase().starts_with("TVS") || ["TVS", "SMAJ", "SMBJ", "SMCJ", "SMF", "P6KE", "1.5KE", "PESD", "USBLC", "TPD", "SP05", "PRTR", "ESD"].iter().any(|k| text.contains(k))
}

/// Protections that stand behind what they protect, or far from the connector.
fn protection(board: &Board) -> Vec<Advice> {
    let mut out = vec![];
    for guard in board.parts.iter().filter(|p| is_protection(p)) {
        let nets: Vec<&str> = board.pads.iter().filter(|p| p.refdes == guard.refdes && !p.net.is_empty() && !is_ground_net(&p.net)).map(|p| p.net.as_str()).collect();
        // the worst of its lines
        let mut worst: Option<(f64, Advice)> = None;
        for net in nets {
            for plug in board.parts.iter().filter(|p| is_connector(&p.refdes) && p.refdes != guard.refdes) {
                let Some((d, at)) = between(board, &plug.refdes, &guard.refdes, Some(net)) else { continue };
                let first = board
                    .parts
                    .iter()
                    .filter(|p| p.refdes != guard.refdes && !is_protection(p) && (p.refdes.starts_with('U') || p.refdes.starts_with('Q')))
                    .filter_map(|p| Some((between(board, &plug.refdes, &p.refdes, Some(net))?.0, p.refdes.as_str())))
                    .min_by(|a, b| a.0.total_cmp(&b.0))
                    .filter(|(x, _)| *x < d);
                let what = match first {
                    Some((x, ic)) => format!("{net}: コネクタ {} から、保護の {} ({d:.1} mm) より先に {ic} ({x:.1} mm) に着きます", plug.refdes, guard.refdes),
                    None if d > ENTRY_MM => format!("{net}: 保護の {} が、コネクタ {} から {d:.1} mm 離れています", guard.refdes, plug.refdes),
                    None => continue,
                };
                if worst.as_ref().is_none_or(|w| d > w.0) {
                    worst = Some((d, say("protection", what, "静電気やサージは、保護の部品に着く前に、途中の配線から基板じゅうに広がります。配線のコイル分のために、離れた保護の部品は間に合いません", "保護の部品 (TVS・ESD) をコネクタのすぐ横に置き、配線は コネクタ → 保護 → IC の順に通します。GND へは太く短く", at)));
                }
            }
        }
        out.extend(worst.map(|w| w.1));
    }
    out
}

fn is_crystal(p: &Part) -> bool {
    let f = p.footprint.to_ascii_uppercase();
    f.contains("XTAL") || f.contains("CRYSTAL") || f.contains("HC49") || (p.refdes.starts_with('Y') && p.refdes[1..].chars().all(|c| c.is_ascii_digit()))
}

/// Tracks of other nets that pass under a crystal with no ground between.
fn crystals(board: &Board, conn: &Connectivity, fills: &[(Side, String, Vec<FillShape>)]) -> Vec<Advice> {
    let layers = board.copper_layers();
    let place = |s: Side| layers.iter().position(|l| *l == s).unwrap_or(0);
    let mut out = vec![];
    for x in board.parts.iter().filter(|p| is_crystal(p)) {
        let Some((lo, hi)) = crate::autoplace::extent(board, &x.refdes) else { continue };
        let own: Vec<&str> = board.pads.iter().filter(|p| p.refdes == x.refdes).map(|p| p.net.as_str()).collect();
        let middle = centre_of(board, x);
        let shielded = |s: Side| {
            let (a, b) = (place(x.side).min(place(s)), place(x.side).max(place(s)));
            fills.iter().any(|(l, n, sh)| is_ground_net(n) && place(*l) > a && place(*l) < b && covered(sh, middle))
        };
        let mut seen: Vec<&str> = vec![];
        for (i, t) in board.tracks.iter().enumerate() {
            let Some(net) = conn.track_net(i) else { continue };
            if own.contains(&net) || is_ground_net(net) || seen.contains(&net) || shielded(t.side) {
                continue;
            }
            let n = (t.a.dist(t.b) / 0.2).ceil().max(1.0) as usize;
            let under = (0..=n).map(|k| Point::new(t.a.x + (t.b.x - t.a.x) * k as f64 / n as f64, t.a.y + (t.b.y - t.a.y) * k as f64 / n as f64)).find(|p| p.x > lo.x && p.x < hi.x && p.y > lo.y && p.y < hi.y);
            if let Some(at) = under {
                seen.push(net);
                out.push(say(
                    "crystal",
                    format!("水晶 {} の下 ({}) を、{net} の配線が通っています", x.refdes, side_name(t.side)),
                    "水晶の回路は、とても小さい電流で振動しています。下を通る信号が結合すると、周波数が揺れたり、発振が止まったりします。逆に、水晶の信号が、その配線に乗って外に出ることもあります",
                    "配線を水晶の外に回します。水晶の下は、GND のベタだけにします",
                    at,
                ));
            }
        }
    }
    out
}

fn side_name(s: Side) -> String {
    s.label()
}

/// Switching nodes with more copper than they need.
fn switching_area(board: &Board, fills: &[(Side, String, Vec<FillShape>)]) -> Vec<Advice> {
    let mut areas: BTreeMap<&str, (f64, Point)> = BTreeMap::new();
    for (_, net, shapes) in fills {
        let switching = switching_name(net) || board.class_of(net).is_some_and(|c| c.role == Role::Switching);
        if switching {
            let at = shapes.iter().flat_map(|s| s.outer.first()).next().copied().unwrap_or_default();
            areas.entry(net).or_insert((0.0, at)).0 += crate::zonefill::fill_area(shapes);
        }
    }
    areas
        .into_iter()
        .filter(|(_, a)| a.0 > NODE_MM2)
        .map(|(net, (area, at))| {
            say(
                "switching_area",
                format!("スイッチングのネット {net} のベタが {area:.0} mm² あります"),
                "電圧が速く上下する銅は、面積に比例して、まわりの配線や外へ電界の雑音を出します",
                "電流を流すのに要る幅だけにして、ベタを小さくします。放熱は、電圧の動かない GND や入力側の銅で取ります",
                at,
            )
        })
        .collect()
}
