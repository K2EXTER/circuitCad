//! Panels: several copies of the board in one sheet, parted by V-grooves or by tabs with mouse bites, with rails for the machines.
//!
//! The board itself stays one board; only the files for the fab are made for the sheet (`files`). Every layer is the single
//! board's own layer written once per copy with its coordinates moved, so a copy cannot differ from the board that was checked.
//! Two things keep the copper off the cuts: near a V-groove the pours stay `V_COPPER` from the edge, and round the mouse bites
//! they keep clear as round any hole.
//!
//! The numbers are JLCPCB's (https://jlcpcb.com/help/article/PCB-Panelization, the mouse bite guide and the V-cut standards, read
//! 2027-01-02). They give no width for the rails and no size for the tooling holes: those are ordinary choices here (5 mm, 2 mm).

use crate::drc::{point_seg, shape_geo, Geo};
use crate::model::*;
use crate::{excellon, export, gerber};
use serde::{Deserialize, Serialize};

/// How the boards are parted.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Cut {
    /// Straight grooves across the whole panel, the boards side by side.
    #[default]
    VCut,
    /// A routed gap bridged by tabs, each with a row of small holes along the edge of the board.
    Bites,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PanelSpec {
    pub cols: usize,
    pub rows: usize,
    pub cut: Cut,
    /// The routed gap between the boards (mm; tabs only).
    pub gap: f64,
    /// Rails at the left and the right, and at the bottom and the top.
    pub rails_x: bool,
    pub rails_y: bool,
    pub rail: f64,
    /// Fiducials on the rails (both sides), and the diameter of the tooling holes (0: none).
    pub fiducials: bool,
    pub tooling: f64,
}

impl Default for PanelSpec {
    fn default() -> Self {
        Self { cols: 2, rows: 2, cut: Cut::VCut, gap: 2.0, rails_x: false, rails_y: true, rail: 5.0, fiducials: true, tooling: 2.0 }
    }
}

pub const MAX_COPIES: usize = 20;
pub const GAP: (f64, f64) = (1.6, 10.0);
pub const RAIL: (f64, f64) = (5.0, 20.0);
pub const TOOLING: (f64, f64) = (1.0, 4.0);
/// Copper to the centre of a V-groove (mm), at least.
const V_COPPER: f64 = 0.4;
/// The mouse bites: diameter, pitch (0.4 mm between the edges), how many in a row, the tab's width.
const BITE: f64 = 0.6;
const BITE_PITCH: f64 = 1.0;
const BITES: usize = 5;
const TAB: f64 = 5.0;
/// One tab at least every this much of an edge (mm).
const TAB_EVERY: f64 = 55.0;
/// How far inside the box round the board its edge may lie for a tab to reach it (mm).
const TAB_REACH: f64 = 3.0;
/// The fiducials: the dot, its opening in the mask, and the centre from the edge of the panel.
const FID: f64 = 1.0;
const FID_OPEN: f64 = 2.0;
const FID_EDGE: f64 = 3.85;

/// A panel worked out: where everything is, in the panel's own coordinates (its lower left corner at 0, 0).
#[derive(Clone, Debug)]
pub struct Plan {
    pub size: (f64, f64),
    /// What each copy's coordinates are moved by.
    pub offsets: Vec<Point>,
    /// The edges of the material: the outside first, then the routed openings.
    pub rings: Vec<Vec<Point>>,
    pub grooves: Vec<[Point; 2]>,
    pub bites: Vec<Point>,
    pub tooling: Vec<Point>,
    pub fiducials: Vec<Point>,
    /// The bites that may touch one board, in the board's coordinates.
    own_bites: Vec<Point>,
    /// What to look at before ordering (Japanese, with what to do).
    pub warnings: Vec<String>,
}

/// Where the line at `t` along an edge meets the outline furthest to the `high` side. `vertical`: a left or right edge (`t` is a y).
fn edge_at(outline: &[Point], vertical: bool, high: bool, t: f64) -> Option<f64> {
    let n = outline.len();
    let turn = |p: Point| if vertical { (p.y, p.x) } else { (p.x, p.y) };
    (0..n)
        .filter_map(|i| {
            let ((ta, va), (tb, vb)) = (turn(outline[i]), turn(outline[(i + 1) % n]));
            ((ta <= t) != (tb <= t)).then(|| va + (vb - va) * (t - ta) / (tb - ta))
        })
        .reduce(|a, b| if high { a.max(b) } else { a.min(b) })
}

/// The copper of the tracks, the vias and the pads (not the pours, which keep clear by themselves).
fn copper(board: &Board) -> Vec<Geo> {
    let tracks = board.tracks.iter().map(|t| Geo::Cap { a: t.a, b: t.b, r: t.width / 2.0 });
    let vias = board.vias.iter().map(|v| Geo::Cap { a: v.pos, b: v.pos, r: v.diameter / 2.0 });
    tracks.chain(vias).chain(board.pads.iter().map(|p| shape_geo(p.pos, p.shape))).collect()
}

/// The places (along the edge) of the tabs of the two opposite edges, and their bites in the board's coordinates per edge.
struct Tabs {
    at: Vec<f64>,
    low: Vec<Point>,
    high: Vec<Point>,
}

fn tabs(board: &Board, lo: Point, hi: Point, vertical: bool, bodies: &[(Point, Point)], copper: &[Geo], warnings: &mut Vec<String>) -> Result<Tabs, String> {
    let (from, to, near, far) = if vertical { (lo.y, hi.y, lo.x, hi.x) } else { (lo.x, hi.x, lo.y, hi.y) };
    let names = if vertical { "左右" } else { "上下" };
    let len = to - from;
    let want = if len < 2.0 * TAB + 4.0 { 1 } else { ((len / TAB_EVERY).ceil() as usize).max(2) };
    let spot = |v: f64, t: f64| if vertical { Point::new(v, t) } else { Point::new(t, v) };
    let bites_at = |high: bool, t: f64| -> Option<Vec<Point>> {
        (0..BITES).map(|k| t + (k as f64 - (BITES - 1) as f64 / 2.0) * BITE_PITCH).map(|q| edge_at(&board.outline, vertical, high, q).map(|v| spot(v, q))).collect()
    };
    // both edges there, near the box and about straight
    let sound = |t: f64| {
        t - TAB / 2.0 >= from && t + TAB / 2.0 <= to && [false, true].iter().all(|&high| {
            let Some(b) = bites_at(high, t) else { return false };
            let v: Vec<f64> = b.iter().map(|p| if vertical { p.x } else { p.y }).collect();
            let (a, z) = v.iter().fold((f64::MAX, f64::MIN), |(a, z), x| (a.min(*x), z.max(*x)));
            z - a <= 1.5 && if high { far - a <= TAB_REACH } else { z - near <= TAB_REACH }
        })
    };
    // no part hangs over the tab, and nothing of copper and no hole is at the bites
    let free = |t: f64| {
        [false, true].iter().all(|&high| {
            let b = bites_at(high, t).unwrap_or_default();
            b.iter().all(|p| copper.iter().all(|g| g.dist_to(*p) >= BITE / 2.0 + 0.3) && board.holes.iter().all(|h| h.pos.dist(*p) >= (h.drill.max(h.slot) + BITE) / 2.0 + 0.5))
                && bodies.iter().all(|(l, h)| {
                    let (bl, bh, out) = if vertical { (l.y, h.y, if high { h.x > far - 0.5 } else { l.x < near + 0.5 }) } else { (l.x, h.x, if high { h.y > far - 0.5 } else { l.y < near + 0.5 }) };
                    !out || bh < t - TAB / 2.0 - 0.5 || bl > t + TAB / 2.0 + 0.5
                })
        })
    };
    let mut at: Vec<f64> = vec![];
    let mut crowded = false;
    for k in 0..want {
        let ideal = from + (k as f64 + 0.5) / want as f64 * len;
        let reach = len / (2.0 * want as f64);
        let tries: Vec<f64> = (0..=(reach / 0.5) as usize).flat_map(|i| [ideal - i as f64 * 0.5, ideal + i as f64 * 0.5]).filter(|t| sound(*t) && at.iter().all(|o| (o - t).abs() >= TAB + 2.0)).collect();
        match tries.iter().find(|t| free(**t)).or(tries.first()) {
            Some(t) => {
                crowded |= !free(*t);
                at.push(*t);
            }
            None => continue,
        }
    }
    if at.is_empty() {
        return Err(format!("基板の{names}の辺に、つなぐ橋 (幅 {TAB} mm) を置ける、まっすぐな所がありません。外形の辺をまっすぐにするか、その向きに並べないでください"));
    }
    if crowded {
        warnings.push(format!("{names}の辺のミシン目の穴の近く (0.3 mm 以内) に、配線・パッド・取付穴があるか、橋の上に部品がはみ出しています。辺のそばの部品や配線を離しましょう。割るときに銅がはがれたり、部品に当たったりします"));
    }
    let all = |high: bool| at.iter().flat_map(|t| bites_at(high, *t).unwrap_or_default()).collect();
    Ok(Tabs { low: all(false), high: all(true), at })
}

fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<[f64; 2]> {
    vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]]
}

/// Works the panel out. `Err` says why it cannot be made (Japanese).
pub fn plan(board: &Board, spec: &PanelSpec) -> Result<Plan, String> {
    let n = board.outline.len();
    let (Some((lo, hi)), true) = (board.bounds(), n >= 3) else { return Err("基板の外形がまだありません。先に外形を決めてください".into()) };
    if spec.cols == 0 || spec.rows == 0 || spec.cols * spec.rows > MAX_COPIES {
        return Err(format!("並べる数は、合わせて 1〜{MAX_COPIES} 枚にしてください"));
    }
    let within = |v: f64, (a, b): (f64, f64)| v >= a - 1e-9 && v <= b + 1e-9;
    if (spec.rails_x || spec.rails_y) && !within(spec.rail, RAIL) {
        return Err(format!("捨て板の幅は {}〜{} mm にしてください", RAIL.0, RAIL.1));
    }
    if spec.tooling != 0.0 && !within(spec.tooling, TOOLING) {
        return Err(format!("位置決めの穴は直径 {}〜{} mm (0 でなし) にしてください", TOOLING.0, TOOLING.1));
    }
    let bites = spec.cut == Cut::Bites;
    if bites && !within(spec.gap, GAP) {
        return Err(format!("基板の間は {}〜{} mm にしてください (ルーターの刃が通る幅です)", GAP.0, GAP.1));
    }
    let (w, h) = (hi.x - lo.x, hi.y - lo.y);
    let (split_x, split_y) = (spec.cols > 1 || spec.rails_x, spec.rows > 1 || spec.rails_y);
    let mut warnings = vec![];
    let gap = if bites { spec.gap } else { 0.0 };
    let edge = |on: bool| if on { spec.rail + gap } else { 0.0 };
    let (ex, ey) = (edge(spec.rails_x), edge(spec.rails_y));
    let size = (2.0 * ex + spec.cols as f64 * w + (spec.cols - 1) as f64 * gap, 2.0 * ey + spec.rows as f64 * h + (spec.rows - 1) as f64 * gap);
    let cells: Vec<(f64, f64)> = (0..spec.rows).flat_map(|r| (0..spec.cols).map(move |c| (c, r))).map(|(c, r)| (ex + c as f64 * (w + gap), ey + r as f64 * (h + gap))).collect();
    let offsets: Vec<Point> = cells.iter().map(|c| Point::new(c.0 - lo.x, c.1 - lo.y)).collect();

    // parts that hang over an edge that is next to something
    let bodies: Vec<(String, Point, Point)> = crate::model3d::part_boxes(board).into_iter().map(|b| (b.refdes, Point::new(b.lo[0], b.lo[1]), Point::new(b.hi[0], b.hi[1]))).collect();
    let over = |l: &Point, u: &Point| {
        let x = if split_x { (lo.x - l.x).max(u.x - hi.x) } else { 0.0 };
        let y = if split_y { (lo.y - l.y).max(u.y - hi.y) } else { 0.0 };
        x.max(y)
    };
    let mut hanging: Vec<&str> = bodies.iter().filter(|(_, l, u)| over(l, u) > if bites { gap - 0.3 } else { 0.05 }).map(|b| b.0.as_str()).collect();
    hanging.dedup();
    if !hanging.is_empty() {
        let fix = if bites { "基板の間を広げるか、はみ出す辺に何も並べないようにしましょう" } else { "はみ出す辺を外側に向けて並べるか、マウスバイトにして間を空けましょう" };
        warnings.push(format!("{} が基板の端からはみ出していて、隣の基板か捨て板に当たります。{fix}", hanging.join("・")));
    }

    let mut out = Plan { size, offsets, rings: vec![], grooves: vec![], bites: vec![], tooling: vec![], fiducials: vec![], own_bites: vec![], warnings: vec![] };
    let to_points = |r: &[[f64; 2]]| -> Vec<Point> { r.iter().map(|q| Point::new(q[0], q[1])).collect() };
    if bites {
        let copper = copper(board);
        let boxes: Vec<(Point, Point)> = bodies.iter().map(|b| (b.1, b.2)).collect();
        let own: Vec<[f64; 2]> = board.outline.iter().map(|p| [p.x, p.y]).collect();
        let turned = crate::geom::signed_area(&board.outline) < 0.0;
        let mut pieces: Vec<Vec<[f64; 2]>> = out
            .offsets
            .iter()
            .map(|o| {
                let mut p: Vec<[f64; 2]> = own.iter().map(|q| [q[0] + o.x, q[1] + o.y]).collect();
                if turned {
                    p.reverse();
                }
                p
            })
            .collect();
        let rail = spec.rail;
        if spec.rails_y {
            pieces.extend([rect(0.0, 0.0, size.0, rail), rect(0.0, size.1 - rail, size.0, size.1)]);
        }
        if spec.rails_x {
            pieces.extend([rect(0.0, 0.0, rail, size.1), rect(size.0 - rail, 0.0, size.0, size.1)]);
        }
        for vertical in [true, false] {
            if !(if vertical { split_x } else { split_y }) {
                continue;
            }
            let t = tabs(board, lo, hi, vertical, &boxes, &copper, &mut warnings)?;
            out.own_bites.extend(t.low.iter().chain(&t.high));
            let (rails, count, line) = if vertical { (spec.rails_x, spec.cols, spec.rows) } else { (spec.rails_y, spec.rows, spec.cols) };
            for other in 0..line {
                for k in 0..count {
                    let cell = if vertical { other * spec.cols + k } else { k * spec.cols + other };
                    let o = out.offsets[cell];
                    for (high, holes) in [(false, &t.low), (true, &t.high)] {
                        // an edge at the outside of the panel has no neighbour
                        let outer = if high { k + 1 == count } else { k == 0 };
                        if outer && !rails {
                            continue;
                        }
                        out.bites.extend(holes.iter().map(|p| Point::new(p.x + o.x, p.y + o.y)));
                        // the tab from this edge to half way over the gap (to the rail: all of it), with a little overlap
                        for at in &t.at {
                            let deep = (0..=20).filter_map(|i| edge_at(&board.outline, vertical, high, at - TAB / 2.0 + TAB * i as f64 / 20.0)).reduce(|a, b| if high { a.min(b) } else { a.max(b) }).unwrap_or(0.0);
                            let (a, z) = (at - TAB / 2.0, at + TAB / 2.0);
                            let far = gap * if outer { 1.0 } else { 0.5 } + 0.01;
                            let (v0, v1) = if high { (deep - 0.01, if vertical { hi.x } else { hi.y } + far) } else { (if vertical { lo.x } else { lo.y } - far, deep + 0.01) };
                            pieces.push(if vertical { rect(v0 + o.x, a + o.y, v1 + o.x, z + o.y) } else { rect(a + o.x, v0 + o.y, z + o.x, v1 + o.y) });
                        }
                    }
                }
            }
        }
        use i_overlay::core::{fill_rule::FillRule, overlay_rule::OverlayRule};
        use i_overlay::float::single::SingleFloatOverlay;
        let none: Vec<Vec<[f64; 2]>> = vec![];
        let joined = pieces.overlay(&none, OverlayRule::Union, FillRule::NonZero);
        if joined.len() != 1 {
            return Err("並べた基板が、1 枚のパネルにつながりません。捨て板の向きを変えるか、外形の辺をまっすぐにしてください".into());
        }
        out.rings = joined[0].iter().map(|r| to_points(r)).collect();
    } else {
        // a groove is a straight line from edge to edge: only a plain rectangle can be parted so
        let on_box = |p: &Point| (p.x - lo.x).abs().min((p.x - hi.x).abs()) < 0.01 || (p.y - lo.y).abs().min((p.y - hi.y).abs()) < 0.01;
        if !board.outline.iter().all(on_box) || (crate::geom::signed_area(&board.outline).abs() - w * h).abs() > 0.01 * (w + h) {
            return Err("V カットは、四角い基板でしか使えません (溝はまっすぐ端から端まで入るので、丸めた角や切り欠きは作れません)。「マウスバイト」にするか、外形を四角にしてください".into());
        }
        out.rings = vec![to_points(&rect(0.0, 0.0, size.0, size.1))];
        let cuts = |from: f64, step: f64, count: usize, rails: bool| -> Vec<f64> { (0..=count).filter(|k| rails || (*k > 0 && *k < count)).map(|k| from + k as f64 * step).collect() };
        let (xs, ys) = (cuts(ex, w, spec.cols, spec.rails_x), cuts(ey, h, spec.rows, spec.rails_y));
        out.grooves.extend(xs.iter().map(|x| [Point::new(*x, -3.0), Point::new(*x, size.1 + 3.0)]));
        out.grooves.extend(ys.iter().map(|y| [Point::new(-3.0, *y), Point::new(size.0 + 3.0, *y)]));
        let close = copper(board).iter().filter(|g| (0..n).any(|i| {
            let (a, b) = (board.outline[i], board.outline[(i + 1) % n]);
            let cut = if (a.x - b.x).abs() < 1e-6 { split_x } else { split_y };
            cut && near_line(g, a, b) < V_COPPER - 1e-9
        })).count();
        if close > 0 {
            warnings.push(format!("V カットの線から {V_COPPER} mm 以内に、配線・ビア・パッドが {close} 個あります。溝で銅が切れます。辺から離しましょう (1 mm 以上が安心です)"));
        }
        if !out.grooves.is_empty() {
            if size.0 < 70.0 || size.1 < 70.0 {
                warnings.push(format!("パネルが {:.1} × {:.1} mm です。V カットは縦横とも 70 mm 以上を求める発注先があります (JLCPCB)。並べる数を増やすか、捨て板を付けるか、マウスバイトにしましょう", size.0, size.1));
            }
            if size.0 > 475.0 || size.1 > 475.0 {
                warnings.push("パネルが 475 mm を超えています。V カットの機械に入らない大きさです (JLCPCB)。並べる数を減らしましょう".into());
            }
            if w.min(h) < 15.0 {
                warnings.push("1 枚の辺が 15 mm より短いので、V カットの追加料金がかかることがあります (JLCPCB)".into());
            }
            if board.thickness_mm() < 0.6 {
                warnings.push("板厚が薄いので、V カットを受け付けない発注先があります (JLCPCB は 0.4 mm の板では不可)。マウスバイトにしましょう".into());
            }
        }
    }

    // the marks on the rails: at the bottom and the top, or else at the left and the right
    if spec.rails_x || spec.rails_y {
        let along = if spec.rails_y { size.0 } else { size.1 };
        let across = if spec.rails_y { size.1 } else { size.0 };
        let put = |t: f64, v: f64| if spec.rails_y { Point::new(t, v) } else { Point::new(v, t) };
        if along >= 30.0 {
            if spec.tooling > 0.0 {
                out.tooling = [5.0, along - 5.0].iter().flat_map(|t| [put(*t, spec.rail / 2.0), put(*t, across - spec.rail / 2.0)]).collect();
            }
            if spec.fiducials {
                // three, not four: a panel put in turned round is seen
                out.fiducials = vec![put(10.0, FID_EDGE), put(along - 10.0, FID_EDGE), put(10.0, across - FID_EDGE)];
            }
        } else if spec.fiducials || spec.tooling > 0.0 {
            warnings.push("捨て板が短い (30 mm 未満) ので、フィデューシャルと位置決めの穴は付けません".into());
        }
    } else if spec.fiducials || spec.tooling > 0.0 {
        warnings.push("捨て板が無いので、フィデューシャルと位置決めの穴は付けません。部品の実装を頼むなら、捨て板を付けましょう".into());
    }
    out.warnings = warnings;
    Ok(out)
}

/// The distance from copper to a straight edge.
fn near_line(g: &Geo, a: Point, b: Point) -> f64 {
    let (lo, hi) = g.bounds();
    // the edge is straight up or level: the box of the copper is as near as the copper
    [lo, hi, Point::new(lo.x, hi.y), Point::new(hi.x, lo.y)].iter().map(|p| point_seg(*p, a, b)).fold(f64::MAX, f64::min)
}

/// The files of the panel, named `<board>_panel.*`: the same set as the single board's.
pub fn files(board: &Board, spec: &PanelSpec) -> Result<Vec<(String, String)>, String> {
    let plan = plan(board, spec)?;
    // the pours keep off the cuts
    let mut clear = board.clone();
    match spec.cut {
        Cut::VCut => clear.rules.edge_clearance = clear.rules.edge_clearance.max(V_COPPER),
        Cut::Bites => clear.holes.extend(plan.own_bites.iter().map(|p| Hole::new(*p, BITE))),
    }
    let (single, kept) = (export::fab_files(board), export::fab_files(&clear));
    let dots = |d: f64| -> Vec<(Point, f64)> { plan.fiducials.iter().map(|p| (*p, d)).collect() };
    let name = format!("{}_panel", board.name);
    let mut out = vec![];
    for ((file, text), (_, clear_text)) in single.into_iter().zip(kept) {
        let ext = &file[board.name.len()..];
        let text = match ext {
            ".GKO" => profile(&plan, board.rules.outline_width),
            "-PTH.DRL" => excellon::plated_at(board, &plan.offsets),
            "-NPTH.DRL" => {
                let bites = plan.bites.iter().map(|p| (BITE, *p));
                excellon::non_plated_at(board, &plan.offsets, &bites.chain(plan.tooling.iter().map(|p| (spec.tooling, *p))).collect::<Vec<_>>())
            }
            ".GTL" | ".GBL" => gerber::repeated(&clear_text, &plan.offsets, &dots(FID)),
            ".GTS" | ".GBS" => gerber::repeated(&text, &plan.offsets, &dots(FID_OPEN)),
            e if e.starts_with(".G") && e[2..].parse::<u8>().is_ok() => gerber::repeated(&clear_text, &plan.offsets, &[]),
            _ => gerber::repeated(&text, &plan.offsets, &[]),
        };
        out.push((format!("{name}{ext}"), text));
    }
    Ok(out)
}

/// The outline layer: the edges of the material, and the grooves as lines over the whole panel marked V-CUT.
fn profile(plan: &Plan, width: f64) -> String {
    let mut g = gerber::GerberLayer::new("Profile,NP");
    for r in &plan.rings {
        for i in 0..r.len() {
            g.line(r[i], r[(i + 1) % r.len()], width);
        }
    }
    for [a, b] in &plan.grooves {
        g.line(*a, *b, width);
        // beside the end of the line, outside the panel
        let size = 1.5;
        let half = crate::strokefont::text_width("V-CUT", size) / 2.0;
        let at = if a.x == b.x { Point::new(b.x, b.y + 1.5) } else { Point::new(b.x + half + 0.8, b.y) };
        for [p, q] in crate::strokefont::text_strokes("V-CUT", size, false) {
            g.line(Point::new(at.x + p.x, at.y + p.y), Point::new(at.x + q.x, at.y + q.y), width);
        }
    }
    g.finish("pcb-core")
}

/// One sentence on what the panel is.
pub fn summary(spec: &PanelSpec, plan: &Plan) -> String {
    let (n, (w, h)) = (plan.offsets.len(), plan.size);
    let how = match spec.cut {
        Cut::VCut => format!("V カット {} 本", plan.grooves.len()),
        Cut::Bites => format!("ミシン目の穴 {} 個", plan.bites.len()),
    };
    format!("{} × {} = {n} 枚、パネル {w:.1} × {h:.1} mm、{how}", spec.cols, spec.rows)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gerber_view::{parse_excellon, Preview};

    fn board() -> Board {
        let mut b = Board::new("p", 40.0, 30.0);
        let pad = |x, y, net: &str| Pad { net: net.into(), refdes: "J1".into(), pin: "1".into(), ..Pad::new(Point::new(x, y), PadShape::Circle { d: 1.8 }, Some(0.9), Side::Top) };
        b.pads.extend([pad(8.0, 8.0, "GND"), pad(30.0, 20.0, "A"), pad(12.0, 20.0, "A")]);
        b.tracks.push(Track { side: Side::Top, a: Point::new(12.0, 20.0), b: Point::new(30.0, 20.0), width: 0.3 });
        b.holes.push(Hole::new(Point::new(35.0, 5.0), 3.2));
        b.zones.push(Zone::new("GND", Side::Top, b.outline.clone()));
        b
    }

    fn picture(b: &Board, s: &PanelSpec) -> Preview {
        Preview::from_files(&files(b, s).unwrap(), 1600).unwrap()
    }

    #[test]
    fn every_copy_is_the_single_board() {
        let b = board();
        let one = Preview::from_files(&export::fab_files(&b), 800).unwrap();
        for s in [PanelSpec::default(), PanelSpec { cut: Cut::Bites, rails_x: true, ..Default::default() }] {
            let (p, pv) = (plan(&b, &s).unwrap(), picture(&b, &s));
            assert_eq!(p.offsets.len(), 4);
            assert!((pv.size_mm.0 - p.size.0).abs() < 1e-6 && (pv.size_mm.1 - p.size.1).abs() < 1e-6, "{:?} {:?}", pv.size_mm, p.size);
            let mut looked = 0;
            for o in &p.offsets {
                // away from the edges, where the pour keeps clear of the cuts
                for (i, j) in (0..34).flat_map(|i| (0..24).map(move |j| (i, j))) {
                    let q = Point::new(3.0 + i as f64 + 0.137, 3.0 + j as f64 + 0.211);
                    let moved = Point::new(q.x + o.x, q.y + o.y);
                    // (not within a pixel of an edge of the copper, where the two grids of pixels may differ)
                    let near = [(0.12, 0.0), (-0.12, 0.0), (0.0, 0.12), (0.0, -0.12)].map(|(x, y)| one.copper_at(Side::Top, Point::new(q.x + x, q.y + y)));
                    if near.iter().any(|n| *n != near[0]) {
                        continue;
                    }
                    assert_eq!(one.copper_at(Side::Top, q), pv.copper_at(Side::Top, moved), "{q:?} {o:?}");
                    assert_eq!(one.hole_at(q), pv.hole_at(moved), "{q:?} {o:?}");
                    looked += one.copper_at(Side::Top, q) as usize;
                }
            }
            assert!(looked > 1000);
        }
    }

    #[test]
    fn grooves_run_over_the_whole_panel_and_the_pour_stays_off_them() {
        let b = board();
        let s = PanelSpec::default();
        let p = plan(&b, &s).unwrap();
        // 2 x 2 with rails at the bottom and the top: one upright groove, three level ones
        assert_eq!((p.grooves.len(), p.size), (4, (80.0, 70.0)));
        assert!(p.warnings.is_empty(), "{:?}", p.warnings);
        let pv = picture(&b, &s);
        let at = |x: f64| pv.copper_at(Side::Top, Point::new(x, 24.0));
        assert!(!at(39.7) && !at(40.3) && at(39.3) && at(40.7));
        // the groove shows in the picture
        assert_eq!(pv.render(false, true, true)[pixel(&pv, Point::new(40.0, 24.0))][0], 224);
        // a dot of each fiducial, in the open
        assert!(p.fiducials.len() == 3 && p.fiducials.iter().all(|f| pv.copper_at(Side::Top, *f) && pv.copper_at(Side::Bottom, *f)));
        assert!(p.tooling.iter().all(|t| pv.hole_at(*t)));
        assert!(files(&b, &s).unwrap().iter().all(|f| f.0.starts_with("p_panel")));

        let mut near = b.clone();
        near.tracks.push(Track { side: Side::Bottom, a: Point::new(39.7, 10.0), b: Point::new(39.7, 20.0), width: 0.3 });
        assert!(plan(&near, &s).unwrap().warnings.iter().any(|w| w.contains("溝で銅が切れます")));
        // an edge that is not cut does not matter
        assert!(plan(&near, &PanelSpec { cols: 1, rows: 3, ..s.clone() }).unwrap().warnings.iter().all(|w| !w.contains("溝で銅")));
        let mut round = b.clone();
        round.outline = crate::outline::round_corners(&b.outline, 2.0);
        assert!(plan(&round, &s).unwrap_err().contains("四角い基板"));
        assert!(plan(&round, &PanelSpec { cut: Cut::Bites, ..s }).is_ok());
    }

    #[test]
    fn tabs_hold_the_panel_together_and_bites_sit_on_the_edges() {
        let b = board();
        let s = PanelSpec { cut: Cut::Bites, rails_x: true, ..Default::default() };
        let p = plan(&b, &s).unwrap();
        // two tabs to an edge, four edges, five holes, four boards
        assert_eq!(p.bites.len(), 2 * 4 * 5 * 4);
        assert!(p.rings.len() > 4, "routed openings: {}", p.rings.len());
        let npth = files(&b, &s).unwrap().into_iter().find(|f| f.0.ends_with("-NPTH.DRL")).unwrap().1;
        assert_eq!(parse_excellon(&npth).unwrap().len(), p.bites.len() + p.tooling.len() + 4);
        for q in &p.bites {
            let on = p.offsets.iter().any(|o| (0..4).any(|i| {
                let (a, z) = (b.outline[i], b.outline[(i + 1) % 4]);
                point_seg(Point::new(q.x - o.x, q.y - o.y), a, z) < 1e-6
            }));
            assert!(on, "{q:?}");
        }
        // the picture: the gap is open between the tabs and bridged at them
        let pv = picture(&b, &s);
        let mid = 5.0 + 2.0 + 40.0 + 1.0;
        let seen = |y: f64| pv.render(false, true, false)[pixel(&pv, Point::new(mid, y))][3] > 200;
        assert!(seen(7.0 + 7.5) && !seen(7.0 + 15.0) && seen(2.5));
        // without rails nothing is cut at the outside
        let bare = plan(&b, &PanelSpec { rails_x: false, rails_y: false, ..s.clone() }).unwrap();
        assert_eq!(bare.bites.len(), 2 * 5 * 8);
        // a round board has its tabs where it is nearly straight
        let mut round = b.clone();
        round.pads.clear();
        round.tracks.clear();
        round.holes.clear();
        round.outline = crate::shape::Shape::circle(Point::new(20.0, 20.0), 20.0).flatten();
        let r = plan(&round, &s).unwrap();
        assert!(!r.bites.is_empty() && r.rings.len() > 1);
        // a pad in the way moves the tab along the edge
        let mut pad = b.clone();
        pad.pads[0].pos = Point::new(1.2, 7.5);
        let moved = plan(&pad, &s).unwrap();
        assert!(moved.warnings.is_empty() && moved.bites.iter().all(|q| moved.offsets.iter().all(|o| q.dist(Point::new(1.2 + o.x, 7.5 + o.y)) > 1.4)));
    }

    fn pixel(pv: &Preview, p: Point) -> usize {
        let f = &pv.frame;
        ((f.y1 - p.y) * f.px) as usize * f.w + ((p.x - f.x0) * f.px) as usize
    }

    #[test]
    fn what_cannot_be_made_says_why() {
        let b = board();
        let bad = |s: PanelSpec, word: &str| assert!(plan(&b, &s).unwrap_err().contains(word), "{word}");
        bad(PanelSpec { cols: 0, ..Default::default() }, "1〜20");
        bad(PanelSpec { cols: 7, rows: 3, ..Default::default() }, "1〜20");
        bad(PanelSpec { rail: 2.0, ..Default::default() }, "捨て板の幅");
        bad(PanelSpec { cut: Cut::Bites, gap: 0.5, ..Default::default() }, "基板の間");
        let small = plan(&b, &PanelSpec { cols: 1, rows: 1, ..Default::default() }).unwrap();
        assert!(small.warnings.iter().any(|w| w.contains("70 mm")));
        let none = plan(&b, &PanelSpec { rails_y: false, ..Default::default() }).unwrap();
        assert!(none.fiducials.is_empty() && none.warnings.iter().any(|w| w.contains("捨て板が無い")));
    }
}
