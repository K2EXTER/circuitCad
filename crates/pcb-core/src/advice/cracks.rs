//! The checks for cracks: ceramic capacitors where the board bends (its edges, screws, connectors), large chips whose joints tire as the
//! board warms and cools, heavy parts held by their leads alone. The distances are the usual ones of the capacitor makers' mounting
//! guides: a ceramic body breaks at a bend of the board that everything else survives, and the crack becomes a short later.

use super::*;

/// How near (mm) to an edge a ceramic capacitor is looked at: broken out along a V groove, or milled out.
const EDGE_V_MM: f64 = 5.0;
const EDGE_MM: f64 = 2.0;
/// From the rim of a screw hole (mm): the head and what bends round it.
const SCREW_MM: f64 = 5.0;
/// A hole from this diameter on (mm) takes a screw.
const SCREW_HOLE: f64 = 2.5;
/// From a connector that is pushed and pulled (mm), for capacitors of 1206 and up.
const PLUG_MM: f64 = 3.0;
/// A standing or lying body from this size on (mm) is heavy for its leads, and its support should be this near (mm).
const HEAVY_MM: f64 = 12.0;
const SUPPORT_MM: f64 = 40.0;

/// The chip size of a footprint's name in inch code ("C_1206" → 1206).
fn chip_code(footprint: &str) -> Option<u32> {
    const CODES: [&str; 10] = ["0402", "0603", "0805", "1206", "1210", "1808", "1812", "2010", "2220", "2512"];
    footprint.split(|c: char| !c.is_ascii_digit()).find(|w| CODES.contains(w)).and_then(|w| w.parse().ok())
}

/// A chip of two pads: its code, the middle, and the unit direction from pad to pad.
fn chip(board: &Board, p: &Part) -> Option<(u32, Point, (f64, f64))> {
    let code = chip_code(&p.footprint)?;
    let pads: Vec<Point> = board.pads.iter().filter(|x| x.refdes == p.refdes).filter(|x| x.drill.is_none()).map(|x| x.pos).collect();
    let [a, b] = pads.as_slice() else { return None };
    let d = a.dist(*b);
    (d > 1e-6).then(|| (code, Point::new((a.x + b.x) / 2.0, (a.y + b.y) / 2.0), ((b.x - a.x) / d, (b.y - a.y) / d)))
}

fn is_ceramic(p: &Part) -> bool {
    let f = p.footprint.to_ascii_uppercase();
    p.refdes.starts_with('C') && !p.refdes.starts_with("CN") && !(f.contains("CP") || f.contains("ELEC") || f.contains("TANT") || f.contains("EIA"))
}

/// The nearest edge of the outline: the distance and the edge's unit direction.
fn nearest_edge(board: &Board, p: Point) -> Option<(f64, (f64, f64))> {
    let n = board.outline.len();
    (0..n)
        .filter_map(|k| {
            let (a, b) = (board.outline[k], board.outline[(k + 1) % n]);
            let l = a.dist(b);
            (l > 1e-6).then(|| (crate::drc::seg_seg(p, p, a, b), ((b.x - a.x) / l, (b.y - a.y) / l)))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
}

fn say(kind: &'static str, what: String, why: &'static str, fix: &'static str, at: Point) -> Advice {
    Advice { topic: Topic::Crack, kind, what, why, fix, at }
}

const BEND: &str = "セラミックコンデンサは曲げに弱く、基板がわずかにしなるだけで中にひびが入ります。見た目では分からず、あとで湿気が入ってショートし、焼けることがあります";

pub(super) fn check(board: &Board, s: &AdviceSettings) -> Vec<Advice> {
    let screws: Vec<(Point, f64)> = board.holes.iter().filter(|h| h.refdes.is_empty() && h.drill >= SCREW_HOLE).map(|h| (h.pos, h.drill)).collect();
    let mut out = vec![];
    for p in board.parts.iter() {
        if let Some((code, mid, axis)) = chip(board, p) {
            let half = 0.254 * f64::from(code / 100) / 2.0;
            if is_ceramic(p) && code >= 603 {
                out.extend(ceramic(board, s, p, code, mid, axis, half, &screws));
            }
            if code >= 1808 {
                out.push(say(
                    "large_chip",
                    format!("{} は大きいチップ部品です ({code})", p.refdes),
                    "基板は、温まるとセラミックより大きく伸びます。大きいチップほど両端のはんだに力がかかり、温度の上下をくり返すと、はんだにひびが入ります",
                    "小さいサイズを並べて使うか、端子の軟らかい品 (樹脂電極・金属の足つき) を選びます。熱くなる部品のそばを避けます",
                    mid,
                ));
            }
        }
        out.extend(heavy(board, p, &screws));
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn ceramic(board: &Board, s: &AdviceSettings, p: &Part, code: u32, mid: Point, axis: (f64, f64), half: f64, screws: &[(Point, f64)]) -> Option<Advice> {
    // a screw first: tightening it bends the board more than breaking it out
    if let Some((d, _)) = screws.iter().map(|(h, dia)| (mid.dist(*h) - dia / 2.0 - half, *h)).min_by(|a, b| a.0.total_cmp(&b.0)).filter(|(d, _)| *d < SCREW_MM) {
        return Some(say("near_screw", format!("コンデンサ {} ({code:04}) が、ネジ穴の縁から {:.1} mm にあります", p.refdes, d.max(0.0)), BEND, "ネジ穴の縁から 5 mm 以上離します。ネジを締めるときと、基板をケースに押し込むときに、いちばんしなる所です", mid));
    }
    let limit = if s.v_cut { EDGE_V_MM } else { EDGE_MM };
    if let Some((d, edge)) = nearest_edge(board, mid) {
        // across the edge: its two ends lie on the line of the strongest bend
        let across = (axis.0 * edge.0 + axis.1 * edge.1).abs() < 0.7;
        let d = d - if across { half } else { 0.0 };
        if across && d < limit - 0.05 {
            return Some(say(
                "edge_across",
                format!("コンデンサ {} ({code:04}) が、基板の端から {:.1} mm で、端に直角に向いています", p.refdes, d.max(0.0)),
                BEND,
                "部品の長いほうを基板の端と平行にするか、端から離します (V カットや手で割る基板は 5 mm 以上)。割るときの曲げの力は、端に直角の向きにかかります",
                mid,
            ));
        }
        if d < 0.4 * limit {
            return Some(say("edge_near", format!("コンデンサ {} ({code:04}) が、基板の端から {:.1} mm にあります", p.refdes, d.max(0.0)), BEND, "基板の端から離します (V カットや手で割る基板は 5 mm 以上、削って切り出す基板は 2 mm 以上)", mid));
        }
    }
    if code >= 1206 {
        let plug = board.parts.iter().filter(|c| is_connector(&c.refdes)).filter_map(|c| Some((between(board, &p.refdes, &c.refdes, None)?.0, c))).min_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((d, c)) = plug.filter(|(d, _)| *d < PLUG_MM) {
            return Some(say("near_plug", format!("コンデンサ {} ({code:04}) が、コネクタ {} の足から {d:.1} mm にあります", p.refdes, c.refdes), BEND, "コネクタから離すか、0805 以下の小さいサイズにします。抜き差しのたびに、コネクタのまわりの基板がしなります", mid));
        }
    }
    None
}

/// Capacitors, coils and transformers with a large body.
fn heavy(board: &Board, p: &Part, screws: &[(Point, f64)]) -> Option<Advice> {
    if !["C", "L", "T"].iter().any(|k| p.refdes.starts_with(k)) || p.refdes.starts_with("CN") || p.refdes.starts_with("TP") || p.refdes.starts_with("TB") {
        return None;
    }
    let (lo, hi) = crate::model3d::body_extent(board, p).or_else(|| crate::autoplace::extent(board, &p.refdes))?;
    let (w, h) = (hi.x - lo.x, hi.y - lo.y);
    if w.min(h) < HEAVY_MM {
        return None;
    }
    let mid = Point::new((lo.x + hi.x) / 2.0, (lo.y + hi.y) / 2.0);
    let near = screws.iter().map(|(s, _)| s.dist(mid)).fold(f64::INFINITY, f64::min);
    let hold = if near.is_finite() && near > SUPPORT_MM {
        format!("、いちばん近いネジ穴まで {near:.0} mm あります")
    } else if near.is_finite() {
        String::new()
    } else {
        "、基板を支えるネジ穴がありません".into()
    };
    Some(say(
        "heavy",
        format!("{} は大きくて重い部品です (本体 {w:.0} × {h:.0} mm){hold}", p.refdes),
        "重い部品は、振動や落下のたびに足の根元のはんだを揺さぶり、輪の形のひび (はんだクラック) を作ります。動く機械の基板で、いちばん多い故障の 1 つです",
        "本体を接着剤 (シリコーン) か結束バンドで基板に留め、近くにネジ穴を置きます。穴のある足は、両面のパッドとスルーホールにすると強くなります",
        mid,
    ))
}
