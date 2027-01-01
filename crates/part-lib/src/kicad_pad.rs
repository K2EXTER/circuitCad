//! The outline of a KiCad pad that is not a plain rectangle, oval or circle: a trapezoid, a free form (`custom`: an anchor and
//! drawn pieces joined), a rectangle with cut corners (`chamfer`), and any pad turned by an angle that is no quarter turn. They become
//! our polygon pads (`pcb_core::polypad`); y goes up here, down in the file.

use crate::kicad::Node;
use pcb_core::model::Point;
use pcb_core::outline::arc_through;
use pcb_core::polypad::{joined, PolyPad};
use pcb_core::shape::{Shape, Vertex};

/// What became of a pad: its outlines (more than one when its pieces do not touch), and whether a hole in one was filled.
pub struct Outlines {
    pub shapes: Vec<Shape>,
    pub filled_hole: bool,
}

/// Does the pad need an outline of its own (rather than one of our plain shapes)?
pub fn needs_outline(pad: &Node, shape: &str, angle: f64) -> bool {
    let slanted = shape != "circle" && (angle / 90.0 - (angle / 90.0).round()).abs() > 1e-6;
    slanted || matches!(shape, "trapezoid" | "custom") || !chamfered(pad, shape).is_empty()
}

fn chamfered<'a>(pad: &'a Node, shape: &str) -> Vec<&'a str> {
    let on = shape == "roundrect" && pad.find("chamfer_ratio").and_then(|n| n.num(0)).is_some_and(|r| r > 0.0);
    if !on {
        return vec![];
    }
    pad.find("chamfer").map(|c| c.items().iter().skip(1).filter_map(|n| n.text()).collect()).unwrap_or_default()
}

/// The point named `name` of a drawn piece, y up.
fn xy(n: &Node, name: &str) -> Option<Point> {
    let p = n.find(name)?;
    Some(Point::new(p.num(0)?, -p.num(1)?))
}

/// The arc from `a` through `m` to `b` as points, both ends in.
fn arc(a: Point, m: Point, b: Point) -> Vec<Point> {
    let mut v = vec![a];
    match arc_through(a, m, b) {
        Some(p) => v.extend(p),
        None => v.push(b),
    }
    v
}

/// A drawn piece of a free-form pad: its points, the width of its line and whether it is filled.
fn piece(g: &Node) -> Option<(Vec<Point>, f64, bool)> {
    let width = g.find("width").and_then(|w| w.num(0)).or_else(|| g.find("stroke")?.find("width")?.num(0)).unwrap_or(0.0).max(0.0);
    let filled = g.find("fill").and_then(|f| f.arg(0)).is_none_or(|f| !matches!(f, "none" | "no"));
    Some(match g.head()? {
        "gr_poly" => {
            let mut pts: Vec<Point> = vec![];
            for n in g.find("pts")?.items().iter().skip(1) {
                match n.head() {
                    Some("xy") => pts.push(Point::new(n.num(0)?, -n.num(1)?)),
                    Some("arc") => pts.extend(arc(xy(n, "start")?, xy(n, "mid")?, xy(n, "end")?)),
                    _ => {}
                }
            }
            (pts, width, filled)
        }
        "gr_line" => (vec![xy(g, "start")?, xy(g, "end")?], width, false),
        "gr_arc" => {
            let (s, e) = (xy(g, "start")?, xy(g, "end")?);
            let pts = match (xy(g, "mid"), g.find("angle").and_then(|a| a.num(0))) {
                (Some(m), _) => arc(s, m, e),
                // (before KiCad 6: the centre, the first point and the angle, clockwise on the screen)
                (None, Some(a)) => {
                    let at = |k: f64| {
                        let (sin, cos) = (-a * k).to_radians().sin_cos();
                        let (x, y) = (e.x - s.x, e.y - s.y);
                        Point::new(s.x + x * cos - y * sin, s.y + x * sin + y * cos)
                    };
                    (0..=32).map(|i| at(i as f64 / 32.0)).collect()
                }
                _ => return None,
            };
            (pts, width, false)
        }
        "gr_curve" => {
            // a Bezier curve: its two ends and two control points
            let p: Vec<Point> = g.find("pts")?.items().iter().skip(1).filter_map(|n| Some(Point::new(n.num(0)?, -n.num(1)?))).collect();
            let [a, b, c, d] = p[..] else { return None };
            let at = |t: f64| {
                let (u, k) = (1.0 - t, [3.0 * (1.0 - t) * (1.0 - t) * t, 3.0 * (1.0 - t) * t * t]);
                Point::new(u * u * u * a.x + k[0] * b.x + k[1] * c.x + t * t * t * d.x, u * u * u * a.y + k[0] * b.y + k[1] * c.y + t * t * t * d.y)
            };
            ((0..=24).map(|i| at(i as f64 / 24.0)).collect(), width, false)
        }
        "gr_rect" => {
            let (a, b) = (xy(g, "start")?, xy(g, "end")?);
            closed(vec![a, Point::new(b.x, a.y), b, Point::new(a.x, b.y)], width, filled)
        }
        "gr_circle" => {
            let (c, e) = (xy(g, "center")?, xy(g, "end")?);
            closed(Shape::circle(c, c.dist(e)).flatten(), width, filled)
        }
        _ => return None,
    })
}

/// A closed line: when it is not filled its first point comes again at the end.
fn closed(mut pts: Vec<Point>, width: f64, filled: bool) -> (Vec<Point>, f64, bool) {
    if !filled {
        pts.extend(pts.first().copied());
    }
    (pts, width, filled)
}

/// A `w` x `h` rectangle with corners of radius `r`, those named in `cut` cut straight, `c` along each side.
fn rect(w: f64, h: f64, r: f64, cut: &[&str], c: f64) -> Shape {
    let (hw, hh) = (w / 2.0, h / 2.0);
    let mut verts = vec![];
    // counter-clockwise from the lower right corner: its centre side by side with the two sides that meet there
    let corners = [("bottom_right", 1.0, -1.0, true), ("top_right", 1.0, 1.0, false), ("top_left", -1.0, 1.0, true), ("bottom_left", -1.0, -1.0, false)];
    for (name, sx, sy, along_x) in corners {
        let cutting = cut.contains(&name);
        let d = if cutting { c } else { r };
        let corner = Point::new(sx * hw, sy * hh);
        if d <= 1e-9 {
            verts.push(Vertex::line(corner));
            continue;
        }
        let (on_x, on_y) = (Point::new(corner.x - sx * d, corner.y), Point::new(corner.x, corner.y - sy * d));
        let (first, last) = if along_x { (on_x, on_y) } else { (on_y, on_x) };
        let k = d * (1.0 - std::f64::consts::FRAC_1_SQRT_2);
        let mid = (!cutting).then(|| Point::new(corner.x - sx * k, corner.y - sy * k));
        verts.push(Vertex { p: first, arc_mid: mid });
        verts.push(Vertex::line(last));
    }
    Shape { verts }
}

fn turned(s: &Shape, angle: f64) -> Shape {
    let (sin, cos) = angle.to_radians().sin_cos();
    let t = |p: Point| Point::new(p.x * cos - p.y * sin, p.x * sin + p.y * cos);
    Shape { verts: s.verts.iter().map(|v| Vertex { p: t(v.p), arc_mid: v.arc_mid.map(t) }).collect() }
}

/// The outlines of the pad round its position; `w` and `h` as the file has them (before the pad is turned by `angle` degrees).
/// `None` when it cannot be read as one.
pub fn outlines(pad: &Node, shape: &str, w: f64, h: f64, angle: f64) -> Option<Outlines> {
    let ratio = |name: &str, d: f64| pad.find(name).and_then(|n| n.num(0)).unwrap_or(d) * w.min(h);
    let mut filled_hole = false;
    let shapes = match shape {
        "rect" => vec![rect(w, h, 0.0, &[], 0.0)],
        "oval" => vec![Shape::rect(-w / 2.0, -h / 2.0, w / 2.0, h / 2.0, w.min(h) / 2.0)],
        "roundrect" => vec![rect(w, h, ratio("roundrect_rratio", pcb_core::model::ROUNDRECT_DEFAULT), &chamfered(pad, shape), ratio("chamfer_ratio", 0.0))],
        "trapezoid" => {
            // the file's two numbers: how much longer one side is than the other, in x (of the left and right sides) and y
            let d = pad.find("rect_delta");
            let (dx, dy) = (d.and_then(|d| d.num(0)).unwrap_or(0.0) / 2.0, d.and_then(|d| d.num(1)).unwrap_or(0.0) / 2.0);
            let (hw, hh) = (w / 2.0, h / 2.0);
            // KiCad's corners, with y turned up
            vec![Shape::from_points(&[Point::new(-hw - dy, -hh - dx), Point::new(hw + dy, -hh + dx), Point::new(hw - dy, hh - dx), Point::new(-hw + dy, hh + dx)])]
        }
        "custom" => {
            let round = pad.find("options").and_then(|o| o.find("anchor")).and_then(|a| a.arg(0)) == Some("circle");
            let anchor = if round { Shape::circle(Point::default(), w / 2.0) } else { rect(w, h, 0.0, &[], 0.0) };
            let mut pieces = vec![(anchor.flatten(), 0.0, true)];
            pieces.extend(pad.find("primitives")?.items().iter().skip(1).filter_map(piece));
            let (all, holes) = joined(&pieces);
            filled_hole = holes > 0;
            all.iter().map(|p| Shape::from_points(p)).collect()
        }
        _ => return None,
    };
    let shapes = shapes.iter().map(|s| if angle.abs() > 1e-6 { turned(s, angle) } else { s.clone() }).collect();
    Some(Outlines { shapes, filled_hole })
}

/// An outline with its position in the copper: where it is (as moved from the pad's own position), and its corners from there.
/// `None` when it is not a plain outline (it crosses itself).
pub fn placed(s: &Shape) -> Option<(Point, Vec<Vertex>)> {
    if PolyPad::new(s).is_ok() {
        return Some((Point::default(), s.verts.clone()));
    }
    let a = pcb_core::polypad::anchor(s)?;
    let m = s.moved(Point::new(-a.x, -a.y));
    PolyPad::new(&m).ok().map(|_| (a, m.verts))
}

#[cfg(test)]
mod tests {
    use crate::kicad::parse_footprint;
    use pcb_core::model::PadShape;

    /// The built pads of a footprint file with `pads` in it, and its warnings.
    fn read(pads: &str) -> (Vec<pcb_core::footprints::FpPad>, Vec<String>) {
        let fp = parse_footprint(&format!("(footprint \"X\" {pads})")).unwrap();
        let w = fp.warnings.clone();
        (pcb_core::package::PackageSpec::Explicit { pads: fp.pads, holes: vec![] }.build("X").unwrap().pads, w)
    }

    fn holds(p: &pcb_core::footprints::FpPad, x: f64, y: f64) -> bool {
        p.shape.contains(x - p.pos.x, y - p.pos.y, 0.0)
    }

    #[test]
    fn a_free_form_pad_keeps_its_outline() {
        // an L: the anchor, and a polygon going right and then down (down is +y in the file)
        let l = "(pad \"1\" smd custom (at 2 1) (size 1 1) (layers \"F.Cu\") (options (clearance outline) (anchor rect)) (primitives (gr_poly (pts (xy -0.5 -0.5) (xy 3 -0.5) (xy 3 4) (xy 2 4) (xy 2 0.5) (xy -0.5 0.5)) (width 0) (fill yes))))";
        let (p, w) = read(l);
        assert!(p.len() == 1 && w.is_empty(), "{w:?}");
        assert!((p[0].shape.area() - (3.5 + 3.5)).abs() < 1e-6, "{}", p[0].shape.area());
        assert_eq!((p[0].pos.x, p[0].pos.y), (2.0, -1.0));
        assert!(holds(&p[0], 4.5, -4.8) && !holds(&p[0], 3.0, -3.0));
        // turned by a quarter turn (counter-clockwise): right becomes up, down becomes right
        let (q, _) = read(&l.replace("(at 2 1)", "(at 2 1 90)"));
        assert!(holds(&q[0], 2.0 + 3.8, -1.0 + 2.5) && !holds(&q[0], 4.0, 0.0), "{:?}", q[0].shape);
        // a thick line and a circle join the anchor; a piece that does not touch is a second pad of the pin
        let (p, _) = read("(pad \"1\" smd custom (at 0 0) (size 1 1) (options (anchor circle)) (primitives (gr_line (start 0 0) (end 3 0) (width 0.4)) (gr_circle (center 3 0) (end 3.6 0) (width 0) (fill yes)) (gr_rect (start 6 -1) (end 7 1) (width 0) (fill yes))))");
        assert!(p.len() == 2 && p.iter().all(|q| q.pin == "1"), "{p:?}");
        let one = |x: f64, y: f64| p.iter().any(|q| holds(q, x, y));
        assert!(one(0.4, 0.0) && one(1.5, 0.19) && !one(1.5, 0.25) && one(3.0, 0.55) && one(6.5, 0.9) && !one(5.0, 0.0));
        // a ring: what it goes round is filled, and that is said
        let (p, w) = read("(pad \"1\" smd custom (at 2 0) (size 0.2 0.2) (primitives (gr_circle (center -2 0) (end 0 0) (width 0.3) (fill no))))");
        assert!(holds(&p[0], 0.0, 0.0) && w.iter().any(|t| t.contains("抜き")), "{w:?}");
    }

    #[test]
    fn curves_and_the_arcs_of_older_files_are_drawn() {
        let pad = |g: &str| read(&format!("(pad \"1\" smd custom (at 0 0) (size 0.4 0.4) (primitives {g}))")).0;
        // a quarter of a circle round (-2, 0), from (0, 0) on clockwise: down on the screen
        let p = pad("(gr_arc (start -2 0) (end 0 0) (angle 90) (width 0.3))");
        assert!(p.len() == 1 && holds(&p[0], -2.0, -2.0) && holds(&p[0], -2.0 + 2f64.sqrt(), -(2f64.sqrt())) && !holds(&p[0], -2.0, 2.0));
        // an arch: the middle of the curve is at three quarters of its control points' height
        let p = pad("(gr_curve (pts (xy 0 0) (xy 0 -2) (xy 3 -2) (xy 3 0)) (width 0.2))");
        assert!(p.len() == 1 && holds(&p[0], 1.5, 1.5) && holds(&p[0], 3.0, 0.05) && !holds(&p[0], 1.5, 1.2));
    }

    #[test]
    fn copper_that_is_not_read_is_said() {
        let front = "(pad \"9\" smd rect (at 0 0) (size 2 2) (layers \"F.Cu\" \"F.Mask\"))";
        // a bigger pad on the back for the heat does not become a front pad; nor does an opening of the paste with the number
        let (p, w) = read(&format!("{front} (pad \"9\" smd rect (at 0 0) (size 4 4) (layers \"B.Cu\")) (pad \"9\" smd rect (at 0 0) (size 5 5) (layers \"F.Paste\"))"));
        assert!(p.len() == 1 && p[0].shape.size().0 == 2.0 && w.len() == 1 && w[0].contains("ピン 9"), "{w:?}");
        // one with all its pads on the back is read
        assert_eq!(read("(pad \"1\" smd rect (at 0 0) (size 1 1) (layers \"B.Cu\"))").0.len(), 1);
        // pieces without a number, and lines in copper; openings and plain holes are no copper
        let (p, w) = read(&format!("{front} (pad \"\" thru_hole circle (at 3 0) (size 1 1) (drill 0.4) (layers \"*.Cu\")) (pad \"\" smd rect (at 0 0) (size 1 1) (layers \"F.Paste\")) (fp_line (start 0 0) (end 3 0) (layer \"F.Cu\") (width 0.2)) (fp_line (start 0 0) (end 3 0) (layer \"F.SilkS\") (width 0.2))"));
        assert!(p.len() == 1 && w.len() == 1 && w[0].contains("パッド 1 個") && w[0].contains("図形 1 個"), "{w:?}");
        let (_, w) = read(&format!("{front} (pad \"\" np_thru_hole circle (at 3 0) (size 1 1) (drill 1) (layers \"*.Cu\" \"*.Mask\"))"));
        assert!(w.is_empty(), "{w:?}");
    }

    #[test]
    fn trapezoids_cut_corners_and_slanted_pads_keep_theirs() {
        // the left side longer by 1 mm, the right one shorter
        let (p, w) = read("(pad \"1\" smd trapezoid (at 0 0) (size 2 2) (rect_delta 1 0))");
        assert!(w.is_empty() && (p[0].shape.area() - 4.0).abs() < 1e-9, "{:?}", p[0].shape);
        assert!(holds(&p[0], -0.95, 1.4) && !holds(&p[0], 0.95, 0.6));
        // one corner cut by 0.5 mm, the others round
        let (p, _) = read("(pad \"9\" smd roundrect (at 0 0) (size 2 2) (roundrect_rratio 0.1) (chamfer_ratio 0.25) (chamfer top_left))");
        assert!(!holds(&p[0], -0.8, 0.8) && holds(&p[0], 0.9, 0.9) && holds(&p[0], -0.74, 0.74) && !holds(&p[0], 0.99, -0.99));
        // turned by 45°
        let (p, w) = read("(pad \"1\" smd rect (at 1 0 45) (size 4 1))");
        assert!(w.is_empty() && holds(&p[0], 1.0 + 1.3, 1.3) && !holds(&p[0], 1.0 + 1.3, -1.3), "{w:?} {:?}", p[0].shape);
        // with a hole: the plain shape, with a word about it
        let (p, w) = read("(pad \"1\" thru_hole rect (at 0 0 45) (size 2 1) (drill 0.6))");
        assert!(!matches!(p[0].shape, PadShape::Poly(_)) && w.len() == 1, "{w:?}");
        // a round pad has no angle to lose
        assert!(read("(pad \"1\" smd circle (at 0 0 30) (size 1 1))").1.is_empty());
    }
}
