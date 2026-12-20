//! The drawing of a KiCad symbol as our drawn symbol (`sch_core::symbol_art::SymArt`): its rectangles, lines, circles, arcs, curves
//! and words, from a `.kicad_sym` (`graphics_sexpr`) or a legacy `.lib` (`graphics_legacy`).
//!
//! Our pins are not placed freely: they sit on the sides of the box, two grid steps apart and centred, with empty places
//! (`PinDef::gap`) before a pin (`CustomSymbol::layout`). So `fit` looks for the box (its half width and height, `SymArt::min_hw` /
//! `min_hh`), the empty places and the shift of the drawing that put every KiCad pin end exactly where our layout puts the pin. One grid
//! step is 1.27 mm (KiCad's 50 mil), so pins 2.54 mm apart are ours two steps apart. When no box fits (pins off the 2.54 mm grid,
//! pins on one side at different depths, a body narrower than our least box), there is no drawing and the part keeps the plain box.
//! A KiCad pin longer than our lead (two steps) gets the rest of its line drawn.

use crate::kicad::Node;
use sch_core::symbol_art::{ArtShape, SymArt};
use sch_core::PinSide;

/// One grid step in mm.
const STEP: f64 = 1.27;

/// A KiCad pin for the fit: its number, side, connection point (mm, KiCad's y up) and length (mm).
#[derive(Clone, Debug, PartialEq)]
pub struct ArtPin {
    pub number: String,
    pub side: PinSide,
    pub x: f64,
    pub y: f64,
    pub len: f64,
}

/// A piece of KiCad's drawing in mm, KiCad's y up (turned into our grid by `fit`).
#[derive(Clone, Debug, PartialEq)]
pub enum Raw {
    Poly(Vec<[f64; 2]>),
    Rect([f64; 2], [f64; 2]),
    Circle([f64; 2], f64),
    /// Start, a point on it, end.
    Arc([f64; 2], [f64; 2], [f64; 2]),
    Text([f64; 2], String, f64),
}

/// A KiCad symbol's drawing as read: its pieces, its pins and whether it hides the pin names.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Drawing {
    pub raw: Vec<Raw>,
    pub pins: Vec<ArtPin>,
    pub hide_names: bool,
}

/// The pins of a `.kicad_sym` symbol's unit 1 (and the shared sub-symbol), with their lengths.
pub fn pins_sexpr(sym: &Node) -> Vec<ArtPin> {
    let mut out = vec![];
    for n in sym.items().iter().skip(1) {
        match n.head() {
            Some("symbol") if wanted(n) => out.extend(pins_sexpr(n)),
            Some("pin") => {
                let (Some(at), Some(num)) = (n.find("at"), n.find("number").and_then(|x| x.arg(0))) else { continue };
                let num = num.trim();
                if num.is_empty() || num == "~" || out.iter().any(|p: &ArtPin| p.number == num) {
                    continue;
                }
                out.push(ArtPin {
                    number: num.to_string(),
                    side: crate::kicad::side_of(at.num(2).unwrap_or(0.0)),
                    x: at.num(0).unwrap_or(0.0),
                    y: at.num(1).unwrap_or(0.0),
                    len: n.find("length").and_then(|l| l.num(0)).unwrap_or(2.54),
                });
            }
            _ => {}
        }
    }
    out
}

/// Does the symbol hide its pin names: `(pin_names hide)`, `(pin_names (offset 0) hide)` or `(pin_names (hide yes))`?
pub fn names_hidden(sym: &Node) -> bool {
    sym.find("pin_names").is_some_and(|p| p.items().iter().skip(1).any(|i| i.text() == Some("hide") || (i.head() == Some("hide") && i.arg(0) != Some("no"))))
}

/// The pins of a legacy part's unit 1 (and shared ones) from its X lines, with their lengths: X name number x y length orientation
/// sizenum sizename unit convert type (mil).
pub fn pins_legacy(lines: &[Vec<String>]) -> Vec<ArtPin> {
    let mut out: Vec<ArtPin> = vec![];
    for w in lines.iter().filter(|w| w.first().map(String::as_str) == Some("X") && w.len() >= 7) {
        let n = |i: usize| w.get(i).and_then(|s| s.parse::<u32>().ok()).unwrap_or(0);
        let number = w[2].trim();
        if n(9) > 1 || n(10) > 1 || number.is_empty() || number == "~" || out.iter().any(|p| p.number == number) {
            continue;
        }
        let mil = |i: usize| w[i].parse::<f64>().ok().map(|v| v * 0.0254);
        let (Some(x), Some(y), Some(len)) = (mil(3), mil(4), mil(5)) else { continue };
        let side = match w[6].as_str() {
            "R" => PinSide::Left,
            "L" => PinSide::Right,
            "U" => PinSide::Bottom,
            _ => PinSide::Top,
        };
        out.push(ArtPin { number: number.to_string(), side, x, y, len });
    }
    out
}

fn xy(n: &Node) -> Option<[f64; 2]> {
    Some([n.num(0)?, n.num(1)?])
}

/// Is a sub-symbol ("NAME_U_S") one to draw: unit 0 (every unit) or 1, body style 0 or 1 (not the De Morgan one)?
fn wanted(n: &Node) -> bool {
    let Some(name) = n.arg(0) else { return true };
    let mut parts = name.rsplit('_');
    let (style, unit) = (parts.next().and_then(|s| s.parse::<u32>().ok()), parts.next().and_then(|s| s.parse::<u32>().ok()));
    match (unit, style) {
        (Some(u), Some(s)) => u <= 1 && s <= 1,
        _ => true,
    }
}

/// The drawing of a `.kicad_sym` symbol (and its sub-symbols of unit 1 and the shared one).
pub fn graphics_sexpr(sym: &Node) -> Vec<Raw> {
    let mut out = vec![];
    for n in sym.items().iter().skip(1) {
        match n.head() {
            Some("symbol") if wanted(n) => out.extend(graphics_sexpr(n)),
            Some("rectangle") => {
                if let (Some(a), Some(b)) = (n.find("start").and_then(xy), n.find("end").and_then(xy)) {
                    out.push(Raw::Rect(a, b));
                }
            }
            Some("polyline") => {
                let pts: Vec<[f64; 2]> = n.find("pts").map(|p| p.find_all("xy").filter_map(xy).collect()).unwrap_or_default();
                if pts.len() >= 2 {
                    out.push(Raw::Poly(pts));
                }
            }
            Some("bezier") => {
                let p: Vec<[f64; 2]> = n.find("pts").map(|p| p.find_all("xy").filter_map(xy).collect()).unwrap_or_default();
                if p.len() == 4 {
                    out.push(Raw::Poly(cubic(&p)));
                }
            }
            Some("circle") => {
                if let (Some(c), Some(r)) = (n.find("center").and_then(xy), n.find("radius").and_then(|r| r.num(0))) {
                    out.push(Raw::Circle(c, r));
                }
            }
            Some("arc") => {
                if let (Some(a), Some(m), Some(b)) = (n.find("start").and_then(xy), n.find("mid").and_then(xy), n.find("end").and_then(xy)) {
                    out.push(Raw::Arc(a, m, b));
                }
            }
            Some("text") => {
                if let (Some(t), Some(at)) = (n.arg(0), n.find("at").and_then(xy)) {
                    let h = n.find("effects").and_then(|e| e.find("font")).and_then(|f| f.find("size")).and_then(|s| s.num(0)).unwrap_or(1.27);
                    out.push(Raw::Text(at, t.to_string(), h));
                }
            }
            _ => {}
        }
    }
    out
}

/// The points along a cubic curve through its four control points.
fn cubic(p: &[[f64; 2]]) -> Vec<[f64; 2]> {
    (0..=16)
        .map(|i| {
            let t = i as f64 / 16.0;
            let u = 1.0 - t;
            let w = [u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t];
            [(0..4).map(|k| w[k] * p[k][0]).sum(), (0..4).map(|k| w[k] * p[k][1]).sum()]
        })
        .collect()
}

/// The drawing lines of a legacy `.lib` part (between DRAW and ENDDRAW, in mil, y up) of unit 0 or 1 and body style 0 or 1:
/// S (rectangle), P (line), C (circle), A (arc), T (words).
pub fn graphics_legacy(lines: &[Vec<String>]) -> Vec<Raw> {
    let mm = |s: &String| s.parse::<f64>().ok().map(|v| v * 0.0254);
    let ok = |u: Option<&String>, c: Option<&String>| {
        let n = |v: Option<&String>| v.and_then(|s| s.parse::<u32>().ok()).unwrap_or(0);
        n(u) <= 1 && n(c) <= 1
    };
    let mut out = vec![];
    for w in lines {
        match w.first().map(String::as_str) {
            // S x1 y1 x2 y2 unit convert thickness fill
            Some("S") if w.len() >= 7 && ok(w.get(5), w.get(6)) => {
                if let (Some(x0), Some(y0), Some(x1), Some(y1)) = (mm(&w[1]), mm(&w[2]), mm(&w[3]), mm(&w[4])) {
                    out.push(Raw::Rect([x0, y0], [x1, y1]));
                }
            }
            // P count unit convert thickness x y ... fill
            Some("P") if w.len() >= 5 && ok(w.get(2), w.get(3)) => {
                let n: usize = w[1].parse().unwrap_or(0);
                let pts: Vec<[f64; 2]> = (0..n).filter_map(|i| Some([mm(w.get(5 + 2 * i)?)?, mm(w.get(6 + 2 * i)?)?])).collect();
                if pts.len() >= 2 {
                    out.push(Raw::Poly(pts));
                }
            }
            // C x y r unit convert thickness fill
            Some("C") if w.len() >= 6 && ok(w.get(4), w.get(5)) => {
                if let (Some(x), Some(y), Some(r)) = (mm(&w[1]), mm(&w[2]), mm(&w[3])) {
                    out.push(Raw::Circle([x, y], r));
                }
            }
            // A x y r start end unit convert thickness fill xs ys xe ye (angles in tenths of a degree, the shorter way round)
            Some("A") if w.len() >= 14 && ok(w.get(6), w.get(7)) => {
                let (Some(x), Some(y), Some(r)) = (mm(&w[1]), mm(&w[2]), mm(&w[3])) else { continue };
                let (Some(a0), Some(a1)) = (w[4].parse::<f64>().ok(), w[5].parse::<f64>().ok()) else { continue };
                let (a0, a1) = ((a0 / 10.0).to_radians(), (a1 / 10.0).to_radians());
                let mut d = a1 - a0;
                while d > std::f64::consts::PI {
                    d -= std::f64::consts::TAU;
                }
                while d < -std::f64::consts::PI {
                    d += std::f64::consts::TAU;
                }
                let at = |a: f64| [x + r * a.cos(), y + r * a.sin()];
                out.push(Raw::Arc(at(a0), at(a0 + d / 2.0), at(a0 + d)));
            }
            // T angle x y size hidden unit convert text ...
            Some("T") if w.len() >= 9 && ok(w.get(6), w.get(7)) && w[5] == "0" => {
                if let (Some(x), Some(y), Some(h)) = (mm(&w[2]), mm(&w[3]), mm(&w[4])) {
                    out.push(Raw::Text([x, y], w[8].replace('~', " "), h));
                }
            }
            _ => {}
        }
    }
    out
}

/// One side's pins for the fit (our grid, y down): the place across (the pin ends' common x or y), the first pin's place along, the
/// empty places before each pin (0 for the first) and the places from the first pin to the last.
struct SideFit {
    across: f64,
    first: f64,
    gaps: Vec<u8>,
    n0: i32,
    /// The pin numbers, in order along.
    numbers: Vec<String>,
}

impl SideFit {
    fn last(&self) -> f64 {
        self.first + 2.0 * (self.n0 - 1) as f64
    }

    /// The empty places before the first pin and after the last for a symbol centred at `shift` along: our layout puts a side's
    /// places at -(n-1), -(n-1)+2, … (`CustomSymbol::layout`).
    fn ends(&self, shift: f64) -> Option<(i32, i32)> {
        let d = near_int(self.first - shift + self.n0 as f64 - 1.0)?;
        Some(if d >= 0 { (d, 0) } else { (0, -d) })
    }
}

fn near_int(v: f64) -> Option<i32> {
    ((v - v.round()).abs() < 1e-3).then_some(v.round() as i32)
}

/// The middle (rounded down) of the pins of two sides, along.
fn middle(a: &Option<SideFit>, b: &Option<SideFit>) -> Option<f64> {
    let s: Vec<&SideFit> = [a, b].into_iter().flatten().collect();
    let lo = s.iter().map(|s| s.first).fold(f64::INFINITY, f64::min);
    let hi = s.iter().map(|s| s.last()).fold(f64::NEG_INFINITY, f64::max);
    (!s.is_empty()).then(|| ((lo + hi) / 2.0).floor())
}

/// The shift along one axis (x for left/right … ) and the box's half size on it, from the pins across it (`lo`/`hi`: left and right,
/// or top and bottom) and the pins along it (`a`/`b`: top and bottom, or left and right). None for the half size when no pin fixes it.
fn axis(lo: &Option<SideFit>, hi: &Option<SideFit>, a: &Option<SideFit>, b: &Option<SideFit>) -> Option<(f64, Option<i32>)> {
    let need = 2.max(a.as_ref().map_or(0, |s| s.n0)).max(b.as_ref().map_or(0, |s| s.n0));
    Some(match (lo, hi) {
        (Some(l), Some(h)) => {
            let c = (l.across + h.across) / 2.0;
            (c, Some(near_int(c - l.across - 2.0)?))
        }
        (Some(l), None) => match middle(a, b) {
            Some(c) => (c, Some(near_int(c - l.across - 2.0)?)),
            None => (l.across + 2.0 + need as f64, None),
        },
        (None, Some(h)) => match middle(a, b) {
            Some(c) => (c, Some(near_int(h.across - c - 2.0)?)),
            None => (h.across - 2.0 - need as f64, None),
        },
        (None, None) => (middle(a, b).unwrap_or(0.0), None),
    })
}

/// The drawing fitted to our pin layout, and the empty places before each pin (by number): None when no layout puts every pin end
/// where KiCad has it.
pub fn fit(raw: &[Raw], pins: &[ArtPin], hide_names: bool) -> Option<(SymArt, Vec<(String, u8)>)> {
    if raw.is_empty() || pins.is_empty() {
        return None;
    }
    // our grid, y down
    let g = |x: f64, y: f64| (x / STEP, -y / STEP);
    let sides = [PinSide::Left, PinSide::Right, PinSide::Top, PinSide::Bottom];
    let mut fits: [Option<SideFit>; 4] = [None, None, None, None];
    for (k, side) in sides.iter().enumerate() {
        let vertical = matches!(side, PinSide::Left | PinSide::Right);
        let mut on: Vec<(f64, f64, &str)> = pins
            .iter()
            .filter(|p| p.side == *side)
            .map(|p| {
                let (x, y) = g(p.x, p.y);
                if vertical { (x, y, p.number.as_str()) } else { (y, x, p.number.as_str()) }
            })
            .collect();
        if on.is_empty() {
            continue;
        }
        on.sort_by(|a, b| a.1.total_cmp(&b.1));
        // every pin end of a side at one depth, on the grid
        near_int(on[0].0)?;
        near_int(on[0].1)?;
        if on.iter().any(|a| (a.0 - on[0].0).abs() > 1e-3) {
            return None;
        }
        let mut gaps = vec![0u8];
        for w in on.windows(2) {
            let step = near_int(w[1].1 - w[0].1)?;
            if step < 2 || step % 2 != 0 {
                return None;
            }
            gaps.push(u8::try_from(step / 2 - 1).ok()?);
        }
        let n0 = on.len() as i32 + gaps.iter().map(|g| *g as i32).sum::<i32>();
        fits[k] = Some(SideFit { across: on[0].0, first: on[0].1, gaps, n0, numbers: on.iter().map(|o| o.2.to_string()).collect() });
    }
    let [l, r, t, b] = &fits;
    let (tx, hw) = axis(l, r, t, b)?;
    let (ty, hh) = axis(t, b, l, r)?;
    // each side's empty places before and after, and the places it takes
    let mut lead = [0i32; 4];
    let mut tail = [0u8; 4];
    let mut places = [0i32; 4];
    for (k, f) in fits.iter().enumerate() {
        if let Some(f) = f {
            let (before, after) = f.ends(if k < 2 { ty } else { tx })?;
            lead[k] = before;
            tail[k] = u8::try_from(after).ok()?;
            places[k] = f.n0 + before + after;
        }
    }
    // the box as our layout makes it must put the pins across where KiCad has them
    let need_w = 2.max(places[2]).max(places[3]);
    let need_h = 2.max(places[0]).max(places[1]);
    if hw.is_some_and(|w| w < need_w) || hh.is_some_and(|h| h < need_h) {
        return None;
    }
    let (hw, hh) = (hw.unwrap_or(need_w), hh.unwrap_or(need_h));
    let across_ok = |f: &Option<SideFit>, want: f64, shift: f64| f.as_ref().is_none_or(|f| (f.across - shift - want).abs() < 1e-3);
    if !(across_ok(l, -(hw as f64 + 2.0), tx) && across_ok(r, hw as f64 + 2.0, tx) && across_ok(t, -(hh as f64 + 2.0), ty) && across_ok(b, hh as f64 + 2.0, ty)) {
        return None;
    }
    // the empty places by pin number
    let mut gaps = vec![];
    for (k, f) in fits.iter().enumerate() {
        let Some(f) = f else { continue };
        for (i, n) in f.numbers.iter().enumerate() {
            let gap = f.gaps[i] as i32 + if i == 0 { lead[k] } else { 0 };
            gaps.push((n.clone(), u8::try_from(gap).ok()?));
        }
    }
    // the drawing in our grid, shifted
    let at = |p: [f64; 2]| {
        let (x, y) = g(p[0], p[1]);
        [(x - tx) as f32, (y - ty) as f32]
    };
    let mut shapes = vec![];
    for piece in raw {
        shapes.push(match piece {
            Raw::Poly(pts) => ArtShape::Line { pts: pts.iter().map(|p| at(*p)).collect() },
            Raw::Rect(a, b) => ArtShape::Rect { a: at(*a), b: at(*b) },
            Raw::Circle(c, rr) => ArtShape::Circle { c: at(*c), r: (*rr / STEP) as f32 },
            Raw::Arc(a, m, e) => arc_of(at(*a), at(*m), at(*e)).unwrap_or_else(|| ArtShape::Line { pts: vec![at(*a), at(*m), at(*e)] }),
            Raw::Text(p, text, h) => ArtShape::Text { at: at(*p), text: text.clone(), size: (*h / STEP) as f32 },
        });
    }
    // the rest of a KiCad pin longer than our lead
    for p in pins {
        let (x, y) = g(p.x, p.y);
        let tip = [(x - tx) as f32, (y - ty) as f32];
        let dir: [f32; 2] = match p.side {
            PinSide::Left => [1.0, 0.0],
            PinSide::Right => [-1.0, 0.0],
            PinSide::Top => [0.0, 1.0],
            PinSide::Bottom => [0.0, -1.0],
        };
        let len = (p.len / STEP) as f32;
        if len > 2.0 + 1e-3 {
            shapes.push(ArtShape::Line { pts: vec![[tip[0] + 2.0 * dir[0], tip[1] + 2.0 * dir[1]], [tip[0] + len * dir[0], tip[1] + len * dir[1]]] });
        }
    }
    let art = SymArt { shapes, no_box: true, no_names: hide_names, min_hw: hw, min_hh: hh, tail };
    Some((art, gaps))
}

/// The arc through three points (our grid, y down) as an `ArtShape::Arc` (angles as on paper, anticlockwise).
fn arc_of(a: [f32; 2], m: [f32; 2], e: [f32; 2]) -> Option<ArtShape> {
    let (ax, ay, mx, my, ex, ey) = (a[0] as f64, a[1] as f64, m[0] as f64, m[1] as f64, e[0] as f64, e[1] as f64);
    let d = 2.0 * (ax * (my - ey) + mx * (ey - ay) + ex * (ay - my));
    if d.abs() < 1e-9 {
        return None;
    }
    let sq = |x: f64, y: f64| x * x + y * y;
    let ux = (sq(ax, ay) * (my - ey) + sq(mx, my) * (ey - ay) + sq(ex, ey) * (ay - my)) / d;
    let uy = (sq(ax, ay) * (ex - mx) + sq(mx, my) * (ax - ex) + sq(ex, ey) * (mx - ax)) / d;
    let r = (ax - ux).hypot(ay - uy);
    // angles as on paper: up is +
    let ang = |x: f64, y: f64| (-(y - uy)).atan2(x - ux).to_degrees().rem_euclid(360.0);
    let (ta, tm, te) = (ang(ax, ay), ang(mx, my), ang(ex, ey));
    let ccw = |t: f64| (t - ta).rem_euclid(360.0);
    let (from, to) = if ccw(tm) < ccw(te) { (ta, te) } else { (te, ta) };
    let round = |v: f64| ((v * 10.0).round() / 10.0) as f32;
    Some(ArtShape::Arc { c: [ux as f32, uy as f32], r: r as f32, from: round(from), to: round(to) })
}

#[cfg(test)]
mod tests {
    use super::*;
    use sch_core::{CustomSymbol, SymPin};

    fn pin(n: &str, side: PinSide, x: f64, y: f64) -> ArtPin {
        ArtPin { number: n.into(), side, x, y, len: 2.54 }
    }

    /// Our layout of the fitted pins: every pin's tip, in grid units.
    fn tips(art: &SymArt, pins: &[ArtPin], gaps: &[(String, u8)]) -> Vec<(String, (i32, i32))> {
        let sym = CustomSymbol {
            name: "X".into(),
            prefix: "U".into(),
            pins: pins.iter().map(|p| SymPin { number: p.number.clone(), name: p.number.clone(), side: p.side, sim_only: false, gap: gaps.iter().find(|g| g.0 == p.number).unwrap().1, kind: None, unit: 0 }).collect(),
            sim: None,
            ratings: None,
            glyph: String::new(),
            shops: Default::default(),
            programming: vec![],
            companions: vec![],
            unit: 0,
            art: Some(art.clone()),
        };
        sym.layout().pins.iter().map(|p| (p.number.clone(), p.tip)).collect()
    }

    /// Our pin tips land where KiCad has the pin ends, shifted by one amount for all (the drawing is shifted the same).
    fn assert_lands(art: &SymArt, pins: &[ArtPin], gaps: &[(String, u8)]) {
        let ours = tips(art, pins, gaps);
        let kicad: Vec<(f64, f64)> = pins.iter().map(|p| (p.x / STEP, -p.y / STEP)).collect();
        let (dx, dy) = (kicad[0].0 - ours[0].1.0 as f64, kicad[0].1 - ours[0].1.1 as f64);
        for ((n, t), k) in ours.iter().zip(&kicad) {
            assert!((k.0 - t.0 as f64 - dx).abs() < 1e-6 && (k.1 - t.1 as f64 - dy).abs() < 1e-6, "pin {n}: ours {t:?}, KiCad {k:?}, shift ({dx}, {dy})");
        }
    }

    #[test]
    fn an_ic_with_a_gap_and_pins_on_three_sides() {
        // a box 10.16 x 15.24 mm; left pins at y = 5.08, 2.54, -5.08 (a gap of two places), right at 0, top at x = 0
        let pins = vec![
            pin("1", PinSide::Left, -10.16, 5.08),
            pin("2", PinSide::Left, -10.16, 2.54),
            pin("3", PinSide::Left, -10.16, -5.08),
            pin("4", PinSide::Right, 10.16, 0.0),
            pin("5", PinSide::Top, 0.0, 10.16),
        ];
        let raw = vec![Raw::Rect([-7.62, 7.62], [7.62, -7.62]), Raw::Text([0.0, 0.0], "IC".into(), 1.27)];
        let (art, gaps) = fit(&raw, &pins, false).expect("fits");
        assert_eq!(gaps.iter().find(|g| g.0 == "3").unwrap().1, 2, "two empty places before pin 3");
        assert_lands(&art, &pins, &gaps);
        // the rectangle 12 by 12 steps, shifted with the pins
        let ArtShape::Rect { a, b } = &art.shapes[0] else { panic!() };
        assert_eq!(((b[0] - a[0]).abs(), (b[1] - a[1]).abs()), (12.0, 12.0));
        assert_eq!((art.min_hw, art.min_hh), (6, 6));
        assert!(art.no_box);
    }

    #[test]
    fn a_transistor_and_a_long_pin() {
        // base left at (-5.08, 0), collector up at (2.54, 5.08), emitter down at (2.54, -5.08); the base pin is 3.81 mm long
        let mut pins = vec![pin("1", PinSide::Left, -5.08, 0.0), pin("2", PinSide::Top, 2.54, 5.08), pin("3", PinSide::Bottom, 2.54, -5.08)];
        pins[0].len = 3.81;
        let raw = vec![Raw::Circle([1.27, 0.0], 2.8), Raw::Poly(vec![[0.635, 1.905], [0.635, -1.905]])];
        let (art, gaps) = fit(&raw, &pins, true).expect("fits");
        assert_lands(&art, &pins, &gaps);
        assert!(art.no_names);
        // the base pin's last step drawn
        assert_eq!(art.shapes.len(), 3);
    }

    #[test]
    fn pins_off_the_grid_or_too_close_keep_the_box() {
        let raw = vec![Raw::Rect([-2.0, 2.0], [2.0, -2.0])];
        // 1.27 mm apart
        assert!(fit(&raw, &[pin("1", PinSide::Left, -5.08, 0.0), pin("2", PinSide::Left, -5.08, -1.27)], false).is_none());
        // left pins at different depths
        assert!(fit(&raw, &[pin("1", PinSide::Left, -5.08, 0.0), pin("2", PinSide::Left, -7.62, -2.54)], false).is_none());
        // left and right ends 5.08 mm apart: narrower than our least box
        assert!(fit(&raw, &[pin("1", PinSide::Left, -2.54, 0.0), pin("2", PinSide::Right, 2.54, 0.0)], false).is_none());
    }

    /// Pins in the upper part of a side only: the empty places after them (`SymArt::tail`) keep them there.
    #[test]
    fn pins_high_on_a_side() {
        let pins = vec![
            pin("1", PinSide::Left, -10.16, 5.08),
            pin("2", PinSide::Left, -10.16, 2.54),
            pin("3", PinSide::Right, 10.16, 5.08),
            pin("4", PinSide::Right, 10.16, -5.08),
            pin("5", PinSide::Bottom, 0.0, -10.16),
        ];
        let raw = vec![Raw::Rect([-7.62, 7.62], [7.62, -7.62])];
        let (art, gaps) = fit(&raw, &pins, false).expect("fits");
        assert!(art.tail[0] > 0, "{:?}", art.tail);
        assert_lands(&art, &pins, &gaps);
    }

    #[test]
    fn arcs_go_the_way_of_their_middle() {
        // KiCad y up: from (1, 0) through (0, 1) to (-1, 0) is the upper half; ours (y down) is the same half, 0 to 180 on paper
        let Some(ArtShape::Arc { from, to, r, .. }) = arc_of([1.0, 0.0], [0.0, -1.0], [-1.0, 0.0]) else { panic!() };
        assert_eq!((from, to), (0.0, 180.0));
        assert!((r - 1.0).abs() < 1e-6);
        // through the bottom: 180 to 360
        let Some(ArtShape::Arc { from, to, .. }) = arc_of([1.0, 0.0], [0.0, 1.0], [-1.0, 0.0]) else { panic!() };
        assert_eq!((from, to), (180.0, 0.0));
    }

    /// A part's pin tips (grid units) and KiCad's pin ends (mm → grid) differ by one shift for every pin.
    fn same_places(def: &crate::PartDef, pins: &[ArtPin]) {
        let sym = def.symbol();
        let ours = sym.layout().pins;
        let (dx, dy) = {
            let k = pins.iter().find(|p| p.number == ours[0].number).unwrap();
            (k.x / STEP - ours[0].tip.0 as f64, -k.y / STEP - ours[0].tip.1 as f64)
        };
        for o in &ours {
            let k = pins.iter().find(|p| p.number == o.number).unwrap();
            assert!((k.x / STEP - o.tip.0 as f64 - dx).abs() < 1e-6 && (-k.y / STEP - o.tip.1 as f64 - dy).abs() < 1e-6, "pin {}", o.number);
        }
    }

    /// A `.kicad_sym` transistor and a legacy `.lib` chip come in with their drawings, the pins where KiCad has them.
    #[test]
    fn imported_parts_keep_their_drawing() {
        let text = r#"(kicad_symbol_lib (version 20211014)
          (symbol "Q_NPN_BCE" (pin_names (offset 0) hide) (in_bom yes)
            (property "Reference" "Q" (at 0 0 0))
            (property "Value" "Q_NPN_BCE" (at 0 0 0))
            (symbol "Q_NPN_BCE_0_1"
              (polyline (pts (xy 0.635 0.635) (xy 2.54 2.54)))
              (polyline (pts (xy 0.635 -0.635) (xy 2.54 -2.54) (xy 2.54 -2.54)))
              (polyline (pts (xy 0.635 1.905) (xy 0.635 -1.905) (xy 0.635 -1.905)))
              (circle (center 1.27 0) (radius 2.8194)))
            (symbol "Q_NPN_BCE_1_1"
              (pin input line (at -5.08 0 0) (length 5.715) (name "B") (number "1"))
              (pin passive line (at 2.54 5.08 270) (length 2.54) (name "C") (number "2"))
              (pin passive line (at 2.54 -5.08 90) (length 2.54) (name "E") (number "3")))))"#;
        let q = &crate::kicad::parse_symbol_file(text).unwrap()[0];
        let def = crate::kicad::to_part(q, None).unwrap();
        let art = def.symbol_art.as_ref().expect("the drawing comes in");
        assert!(art.no_box && art.no_names);
        same_places(&def, &q.drawing.as_ref().unwrap().pins);
        // the base pin is longer than our lead: the rest of it is drawn
        assert_eq!(art.shapes.len(), 5);

        let lib = "EESchema-LIBRARY Version 2.4\nDEF CHIP U 0 40 Y Y 1 F N\nF0 \"U\" 0 0 50 H V C CNN\nDRAW\nS -200 300 200 -300 0 1 10 f\nT 0 0 0 50 0 0 1 CHIP Normal 0 C C\nX IN 1 -400 200 200 R 50 50 1 1 I\nX EN 2 -400 0 200 R 50 50 1 1 I\nX OUT 3 400 200 200 L 50 50 1 1 O\nX GND 4 0 -500 200 U 50 50 1 1 W\nENDDRAW\nENDDEF\n";
        let c = &crate::kicad::parse_symbol_file(lib).unwrap()[0];
        let def = crate::kicad::to_part(c, None).unwrap();
        let art = def.symbol_art.as_ref().expect("the drawing comes in");
        assert!(!art.no_names);
        // the box, the words and the rest of the four 5.08 mm pins
        assert_eq!(art.shapes.len(), 6);
        same_places(&def, &c.drawing.as_ref().unwrap().pins);
    }

    #[test]
    fn the_drawing_is_read_from_both_formats() {
        let sym = crate::kicad::parse_sexpr(
            r#"(symbol "X" (symbol "X_0_1" (rectangle (start -2.54 2.54) (end 2.54 -2.54)) (polyline (pts (xy 0 0) (xy 1 1))))
               (symbol "X_1_1" (circle (center 0 0) (radius 1)) (arc (start 1 0) (mid 0 1) (end -1 0)) (text "K" (at 0 0 0) (effects (font (size 1.27 1.27)))))
               (symbol "X_1_2" (circle (center 9 9) (radius 1)))
               (symbol "X_2_1" (circle (center 8 8) (radius 1))))"#,
        )
        .unwrap();
        let g = graphics_sexpr(&sym);
        // the De Morgan style and unit 2 are left out
        assert_eq!(g.len(), 5, "{g:?}");
        let lines: Vec<Vec<String>> = ["S -100 100 100 -100 0 1 10 f", "P 2 0 1 0 0 0 100 100 N", "C 0 0 50 0 1 0 N", "A 0 0 50 0 1800 0 1 0 N 50 0 -50 0", "T 0 0 0 50 0 0 1 K Normal 0 C C", "C 0 0 50 2 1 0 N"]
            .iter()
            .map(|l| l.split_whitespace().map(String::from).collect())
            .collect();
        let g = graphics_legacy(&lines);
        assert_eq!(g.len(), 5, "{g:?}");
        assert_eq!(g[0], Raw::Rect([-2.54, 2.54], [2.54, -2.54]));
        assert!(matches!(&g[4], Raw::Text(_, t, _) if t == "K"));
    }
}
