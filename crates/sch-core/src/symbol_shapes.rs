//! The schematic symbols as line segments and circles in grid units (no drawing library): the app and the browser version both paint
//! these. Pin positions come from `Kind::pins` / `CustomSymbol::layout`; this is only how the parts look.

use crate::{Component, CustomSymbol, Kind, Pt};

pub enum Sh {
    L(f32, f32, f32, f32),
    C(f32, f32, f32),
}

pub fn symbol(kind: Kind) -> Vec<Sh> {
    use Sh::*;
    match kind {
        Kind::Resistor => vec![
            L(-2., 0., -1., 0.),
            L(1., 0., 2., 0.),
            L(-1., -0.4, 1., -0.4),
            L(-1., 0.4, 1., 0.4),
            L(-1., -0.4, -1., 0.4),
            L(1., -0.4, 1., 0.4),
        ],
        // a resistor with the wiper (pin 2) coming down onto the track as an arrow
        Kind::Pot => vec![
            L(-2., 0., -1., 0.),
            L(1., 0., 2., 0.),
            L(-1., -0.4, 1., -0.4),
            L(-1., 0.4, 1., 0.4),
            L(-1., -0.4, -1., 0.4),
            L(1., -0.4, 1., 0.4),
            L(0., -2., 0., -0.45),
            L(0., -0.45, -0.3, -0.95),
            L(0., -0.45, 0.3, -0.95),
        ],
        Kind::Capacitor => vec![
            L(-2., 0., -0.25, 0.),
            L(0.25, 0., 2., 0.),
            L(-0.25, -0.8, -0.25, 0.8),
            L(0.25, -0.8, 0.25, 0.8),
        ],
        Kind::Inductor => {
            let mut v = vec![L(-2., 0., -1.2, 0.), L(1.2, 0., 2., 0.)];
            let n = 48;
            let pt = |i: i32| {
                let x = -1.2 + 2.4 * i as f32 / n as f32;
                (x, -0.5 * (std::f32::consts::PI * (x + 1.2) / 0.6).sin().abs())
            };
            for i in 0..n {
                let (a, b) = (pt(i), pt(i + 1));
                v.push(L(a.0, a.1, b.0, b.1));
            }
            v
        }
        Kind::Diode | Kind::Led => {
            let mut v = vec![
                L(-2., 0., -0.6, 0.),
                L(0.6, 0., 2., 0.),
                L(-0.6, -0.6, -0.6, 0.6),
                L(-0.6, -0.6, 0.6, 0.),
                L(-0.6, 0.6, 0.6, 0.),
                L(0.6, -0.6, 0.6, 0.6),
            ];
            if kind == Kind::Led {
                v.extend([L(0., -0.9, 0.6, -1.5), L(0.6, -0.9, 1.2, -1.5)]);
                v.extend(crate::glyphs::led_arrow_heads());
            }
            v
        }
        Kind::VSource => vec![
            L(0., -2., 0., -1.2),
            L(0., 1.2, 0., 2.),
            C(0., 0., 1.2),
            L(-0.25, -0.6, 0.25, -0.6),
            L(0., -0.85, 0., -0.35),
            L(-0.25, 0.6, 0.25, 0.6),
        ],
        // a circle with an arrow pointing to pin +: the way the current leaves the source
        Kind::ISource => vec![
            L(0., -2., 0., -1.2),
            L(0., 1.2, 0., 2.),
            C(0., 0., 1.2),
            L(0., 0.7, 0., -0.7),
            L(0., -0.7, -0.3, -0.3),
            L(0., -0.7, 0.3, -0.3),
        ],
        Kind::Npn => vec![
            C(0.5, 0., 1.7),
            L(-2., 0., -0.5, 0.),
            L(-0.5, -1., -0.5, 1.),
            L(-0.5, -0.4, 2., -2.),
            L(-0.5, 0.4, 2., 2.),
            L(1.2, 1.5, 2., 2.),
            L(1.5, 1.1, 2., 2.),
        ],
        Kind::Header(n) => {
            let mut v = vec![
                L(0., -1., 1.2, -1.),
                L(0., -1., 0., 2. * n as f32 - 1.),
                L(1.2, -1., 1.2, 2. * n as f32 - 1.),
                L(0., 2. * n as f32 - 1., 1.2, 2. * n as f32 - 1.),
            ];
            for i in 0..n as i32 {
                v.push(L(1.2, 2. * i as f32, 2., 2. * i as f32));
                v.push(C(0.6, 2. * i as f32, 0.25));
            }
            v
        }
        Kind::Ground => vec![
            L(0., 0., 0., 0.5),
            L(-0.8, 0.5, 0.8, 0.5),
            L(-0.5, 0.8, 0.5, 0.8),
            L(-0.2, 1.1, 0.2, 1.1),
        ],
        Kind::Power => vec![L(0., 0., 0., -0.6), L(-0.6, -0.6, 0.6, -0.6)],
        Kind::Custom => vec![],
    }
}

/// What a voltage source's value says it produces, so the symbol can show it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SourceShape {
    Dc,
    Sine,
    Pulse,
    Other,
}

pub fn source_shape(value: &str) -> SourceShape {
    let v = value.trim().to_ascii_uppercase();
    if v.starts_with("SIN") {
        SourceShape::Sine
    } else if v.starts_with("PULSE") {
        SourceShape::Pulse
    } else if v.starts_with("PWL") || v.starts_with("NOISE") {
        SourceShape::Other
    } else {
        SourceShape::Dc
    }
}

/// A voltage source's symbol: a circle with +/- for DC, a sine wave for an AC source, a square
/// wave for a pulse source (a small + near the top still marks pin 1).
pub fn source_symbol(value: &str) -> Vec<Sh> {
    use Sh::*;
    let shape = source_shape(value);
    if shape == SourceShape::Dc {
        return symbol(Kind::VSource);
    }
    let mut v = vec![L(0., -2., 0., -1.2), L(0., 1.2, 0., 2.), C(0., 0., 1.2), L(-0.2, -0.85, 0.2, -0.85), L(0., -1.05, 0., -0.65)];
    match shape {
        SourceShape::Sine => {
            let n = 16;
            let pt = |i: i32| {
                let x = -0.8 + 1.6 * i as f32 / n as f32;
                (x, 0.2 - 0.4 * (2.0 * std::f32::consts::PI * (x + 0.8) / 1.6).sin())
            };
            for i in 0..n {
                let (a, b) = (pt(i), pt(i + 1));
                v.push(L(a.0, a.1, b.0, b.1));
            }
        }
        SourceShape::Pulse => {
            let pts = [(-0.9, 0.6), (-0.45, 0.6), (-0.45, -0.1), (0.1, -0.1), (0.1, 0.6), (0.9, 0.6)];
            for w in pts.windows(2) {
                v.push(L(w[0].0, w[0].1, w[1].0, w[1].1));
            }
        }
        _ => {
            // arbitrary waveform: a zigzag
            let pts = [(-0.9, 0.5), (-0.4, -0.1), (0.0, 0.4), (0.4, 0.0), (0.9, 0.5)];
            for w in pts.windows(2) {
                v.push(L(w[0].0, w[0].1, w[1].0, w[1].1));
            }
        }
    }
    v
}

/// Local bounding box (xmin, xmax, ymin, ymax).
pub fn extents(kind: Kind) -> (f32, f32, f32, f32) {
    match kind {
        Kind::VSource | Kind::ISource => (-1.4, 1.4, -2., 2.),
        Kind::Npn => (-2., 2., -2., 2.),
        Kind::Header(n) => (0., 2., -1., 2. * n as f32 - 1.),
        Kind::Custom => (-2., 2., -2., 2.),
        Kind::Ground => (-1., 1., 0., 1.2),
        Kind::Power => (-1., 1., -1., 0.),
        _ => (-2., 2., -1., 1.),
    }
}

pub fn sym_extents(sym: &CustomSymbol) -> (f32, f32, f32, f32) {
    if sym.has_art() {
        // the box with its leads, and the drawing where it reaches farther
        let l = sym.layout();
        let (w, h) = ((l.hw + 2) as f32, (l.hh + 2) as f32);
        let (mut x0, mut x1, mut y0, mut y1) = if sym.art.as_ref().is_some_and(|a| a.no_box) {
            // no box: the pins' tips and the drawing
            let mut b = (0f32, 0f32, 0f32, 0f32);
            for p in &l.pins {
                b = (b.0.min(p.tip.0 as f32), b.1.max(p.tip.0 as f32), b.2.min(p.tip.1 as f32), b.3.max(p.tip.1 as f32));
            }
            b
        } else {
            (-w, w, -h, h)
        };
        if let Some(b) = sym.art.as_ref().and_then(|a| a.bounds()) {
            (x0, x1, y0, y1) = (x0.min(b.0), x1.max(b.1), y0.min(b.2), y1.max(b.3));
        }
        return (x0, x1, y0, y1);
    }
    if sym.is_two_lead_glyph() {
        return (-2., 2., -1., 1.);
    }
    let l = sym.layout();
    // a compact diode / battery: the leads are the whole width, the body is one step each side of the line
    if l.hw == 0 && l.hh == 1 {
        // (a four-pin crystal also has its case pins below the body)
        let bottom = l.pins.iter().map(|p| p.tip.1).max().unwrap_or(0).max(1);
        return (-2., 2., -1., bottom as f32);
    }
    let (w, h) = ((l.hw + 2) as f32, (l.hh + 2) as f32);
    (-w, w, -h, h)
}

pub fn comp_extents(c: &Component) -> (f32, f32, f32, f32) {
    match &c.custom {
        Some(sym) => sym_extents(sym),
        None => match c.kind {
            Kind::Header(n) if c.two_columns => (-2., 2., -1., 2. * n.div_ceil(2) as f32 - 1.),
            _ => extents(c.kind),
        },
    }
}

/// A pin header's body and pins: one row (the pins pointing right) or two (odd ones left, even ones right); a male header's
/// contacts are dots, a socket's are cups open towards the pin.
pub fn header_symbol(n: u8, rows: u8, socket: bool) -> Vec<Sh> {
    use Sh::*;
    let rows_n = if rows == 2 { n.div_ceil(2) } else { n } as f32;
    let bottom = 2. * rows_n - 1.;
    let (x0, x1) = if rows == 2 { (-1.2, 1.2) } else { (0., 1.2) };
    let mut v = vec![L(x0, -1., x1, -1.), L(x0, -1., x0, bottom), L(x1, -1., x1, bottom), L(x0, bottom, x1, bottom)];
    for i in 0..n as i32 {
        // (side: +1 the pin points right, -1 left; the contact's middle)
        let (side, y, mid) = if rows == 2 { (if i % 2 == 0 { -1. } else { 1. }, 2. * (i / 2) as f32, if i % 2 == 0 { -0.6 } else { 0.6 }) } else { (1., 2. * i as f32, 0.6) };
        v.push(L(side * 1.2, y, side * 2., y));
        if socket {
            // a cup open towards the pin
            let (inner, outer) = (mid - side * 0.25, mid + side * 0.25);
            v.push(L(inner, y - 0.3, outer, y - 0.3));
            v.push(L(inner, y + 0.3, outer, y + 0.3));
            v.push(L(inner, y - 0.3, inner, y + 0.3));
        } else {
            v.push(C(mid, y, 0.25));
        }
    }
    v
}


/// The area a part occupies on the sheet (xmin, xmax, ymin, ymax) after rotation. Ground and
/// power symbols have none: they are meant to sit on a pin or wire next to a part.
pub fn sheet_box(kind: Kind, ext: (f32, f32, f32, f32), pos: Pt, rot: u8) -> Option<(f32, f32, f32, f32)> {
    if kind.is_power_symbol() {
        return None;
    }
    Some(symbol_box(ext, pos, rot))
}

/// The area any symbol's drawing takes on the sheet (xmin, xmax, ymin, ymax) after rotation, ground and power symbols too.
pub fn symbol_box(ext: (f32, f32, f32, f32), pos: Pt, rot: u8) -> (f32, f32, f32, f32) {
    let mut b = (f32::MAX, f32::MIN, f32::MAX, f32::MIN);
    for corner in [(ext.0, ext.2), (ext.1, ext.2), (ext.0, ext.3), (ext.1, ext.3)] {
        let (x, y) = rot_f(corner, rot);
        b = (b.0.min(x), b.1.max(x), b.2.min(y), b.3.max(y));
    }
    (b.0 + pos.0 as f32, b.1 + pos.0 as f32, b.2 + pos.1 as f32, b.3 + pos.1 as f32)
}

/// Parts that merely touch (a pin on a neighbour's edge) do not overlap.
pub fn boxes_overlap(a: (f32, f32, f32, f32), b: (f32, f32, f32, f32)) -> bool {
    const EPS: f32 = 1e-3;
    a.0 < b.1 - EPS && b.0 < a.1 - EPS && a.2 < b.3 - EPS && b.2 < a.3 - EPS
}

pub fn rot_f(p: (f32, f32), rot: u8) -> (f32, f32) {
    let mut q = p;
    for _ in 0..(rot % 4) {
        q = (-q.1, q.0);
    }
    q
}

/// Every line and circle of a part as it is drawn, in grid units around the part's position before its turn (`rot_f` turns them):
/// the standard body of a library part when it has one, a chip part as the basic resistor / capacitor / inductor with leads to its
/// pins, else the box with its pins (and a mark inside: a gate, a regulator). Text (pin names and numbers, the value) is not here.
pub fn component_shapes(c: &Component) -> Vec<Sh> {
    use crate::glyphs::{body, body_glyph, is_thermistor, overlay, overlay_glyph, thermistor_mark};
    let Some(sym) = &c.custom else {
        return match c.kind {
            Kind::VSource => source_symbol(&c.value),
            // (drawn in two columns only when chosen so: a header of before keeps its one column, whatever its footprint)
            Kind::Header(n) => header_symbol(n, if c.two_columns { 2 } else { 1 }, c.header_form().1),
            _ => symbol(c.kind),
        };
    };
    let l = sym.layout();
    if sym.has_art() {
        return art_body(sym, &l);
    }
    if let Some(shapes) = body_glyph(sym).and_then(|g| body(g, &l)) {
        return shapes;
    }
    let chip = match sym.glyph.as_str() {
        "capacitor" | "electrolytic" => Some(Kind::Capacitor),
        "resistor" => Some(Kind::Resistor),
        "inductor" => Some(Kind::Inductor),
        _ => None,
    };
    if let Some(kind) = chip.filter(|_| sym.is_two_lead_glyph()) {
        let mut v: Vec<Sh> = l.pins.iter().map(|p| Sh::L(p.tip.0 as f32, p.tip.1 as f32, if p.tip.0 < 0 { -2.0 } else { 2.0 }, 0.0)).collect();
        v.extend(symbol(kind));
        if is_thermistor(sym) {
            v.extend(thermistor_mark());
        }
        if sym.glyph == "electrolytic" {
            v.extend([Sh::L(-1.5, -0.9, -0.9, -0.9), Sh::L(-1.2, -1.2, -1.2, -0.6)]);
        }
        return v;
    }
    let (hw, hh) = (l.hw as f32, l.hh as f32);
    let mut v = vec![Sh::L(-hw, -hh, hw, -hh), Sh::L(hw, -hh, hw, hh), Sh::L(hw, hh, -hw, hh), Sh::L(-hw, hh, -hw, -hh)];
    v.extend(l.pins.iter().map(|p| Sh::L(p.tip.0 as f32, p.tip.1 as f32, p.edge.0 as f32, p.edge.1 as f32)));
    if let Some(g) = overlay_glyph(sym) {
        v.extend(overlay(g, &l));
    }
    v
}

/// How far from a drawn line a click still picks the part, in grid units.
pub const PICK_MARGIN: f32 = 0.5;

/// Is the point `p` (grid units, around the part's position before its turn, as `component_shapes`) on the part as it is drawn:
/// within `margin` of one of its lines or circles, inside a circle, or inside the body (the box around the lines that are not a
/// lead from a pin: an IC's box, a resistor's rectangle, an op amp's triangle). The empty corners of the part's extent around
/// a small body (a resistor's leads, a ground symbol) do not count.
pub fn shapes_hit(c: &Component, p: (f32, f32), margin: f32) -> bool {
    let shapes = component_shapes(c);
    let back = (4 - c.rot % 4) % 4;
    let pins: Vec<(f32, f32)> = c.pins().into_iter().map(|(_, at)| rot_f(((at.0 - c.pos.0) as f32, (at.1 - c.pos.1) as f32), back)).collect();
    let at_pin = |x: f32, y: f32| pins.iter().any(|q| (q.0 - x).abs() < 0.01 && (q.1 - y).abs() < 0.01);
    let seg = |a: (f32, f32), b: (f32, f32)| {
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let l2 = dx * dx + dy * dy;
        let t = if l2 == 0.0 { 0.0 } else { (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / l2).clamp(0.0, 1.0) };
        (p.0 - a.0 - t * dx).hypot(p.1 - a.1 - t * dy)
    };
    let mut body: Option<(f32, f32, f32, f32)> = None;
    let mut grow = |x: f32, y: f32| body = Some(body.map_or((x, x, y, y), |b| (b.0.min(x), b.1.max(x), b.2.min(y), b.3.max(y))));
    for s in &shapes {
        match *s {
            Sh::L(x0, y0, x1, y1) => {
                if seg((x0, y0), (x1, y1)) <= margin {
                    return true;
                }
                if !(at_pin(x0, y0) || at_pin(x1, y1)) {
                    grow(x0, y0);
                    grow(x1, y1);
                }
            }
            Sh::C(x, y, r) => {
                if (p.0 - x).hypot(p.1 - y) <= r + margin {
                    return true;
                }
                grow(x - r, y - r);
                grow(x + r, y + r);
            }
        }
    }
    body.is_some_and(|(x0, x1, y0, y1)| p.0 >= x0 && p.0 <= x1 && p.1 >= y0 && p.1 <= y1)
}

/// A part with its own drawing (`CustomSymbol::art`): the box (unless left out), the leads from the pins to the box edge, and
/// the drawing's lines and circles. Its words are `SymArt::texts`.
pub fn art_body(sym: &CustomSymbol, l: &crate::SymLayout) -> Vec<Sh> {
    let art = sym.art.clone().unwrap_or_default();
    let (hw, hh) = (l.hw as f32, l.hh as f32);
    let mut v = if art.no_box { vec![] } else { vec![Sh::L(-hw, -hh, hw, -hh), Sh::L(hw, -hh, hw, hh), Sh::L(hw, hh, -hw, hh), Sh::L(-hw, hh, -hw, -hh)] };
    v.extend(l.pins.iter().map(|p| Sh::L(p.tip.0 as f32, p.tip.1 as f32, p.edge.0 as f32, p.edge.1 as f32)));
    v.extend(art.lines());
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A drawing replaces the standard glyph, keeps the pins where the box puts them, and widens the part's extent.
    #[test]
    fn a_drawn_symbol_keeps_its_pins_and_drops_the_glyph() {
        use crate::symbol_art::{ArtShape, SymArt};
        use crate::{PinSide, SymPin};
        let pin = |n: &str, side| SymPin { number: n.into(), name: n.into(), side, sim_only: false, gap: 0, kind: None, unit: 0 };
        let mut sym = CustomSymbol { unit: 0, name: "1N4148".into(), prefix: "D".into(), pins: vec![pin("1", PinSide::Left), pin("2", PinSide::Right)], sim: None, ratings: None, glyph: "diode".into(), shops: Default::default(), programming: vec![], companions: vec![], art: None };
        assert_eq!(crate::glyphs::body_glyph(&sym), Some("diode"));
        sym.art = Some(SymArt { shapes: vec![ArtShape::Circle { c: [0.0, 0.0], r: 6.0 }], no_box: true, ..Default::default() });
        assert_eq!(crate::glyphs::body_glyph(&sym), None);
        let l = sym.layout();
        assert_eq!((l.hw, l.hh), (2, 2), "the box layout, not the small diode");
        assert_eq!(l.pins[0].tip, (-4, 0));
        let shapes = art_body(&sym, &l);
        // two leads and the circle; no box
        assert_eq!(shapes.len(), 3);
        assert_eq!(sym_extents(&sym), (-6.0, 6.0, -6.0, 6.0));
        // the least box size spreads the box (the pins stay centred on its sides)
        sym.art.as_mut().unwrap().min_hw = 4;
        assert_eq!(sym.layout().pins[0].tip, (-6, 0));
    }

    /// A click picks a part on its lines, inside its body and near them, not in the empty corners of its extent.
    #[test]
    fn a_part_is_picked_on_its_drawing_not_its_whole_extent() {
        let mut c = Component { refdes: "R1".into(), kind: Kind::Resistor, value: "1k".into(), pos: (10, 10), rot: 0, footprint: String::new(), custom: None, sim_only: false, pin_names: vec![], theta: 0.0, tc_ppm: 0.0, cth: 0.0, t_max: 0.0, zth: vec![], theta_jc: 0.0, heatsink: 0.0, sub: None, shops: Default::default(), maker: String::new(), mpn: String::new(), fields: Default::default(), dnp: false, mount: None, adapter: None, two_columns: false, contact: None };
        let hit = |c: &Component, p| shapes_hit(c, p, PICK_MARGIN);
        assert!(hit(&c, (0.0, 0.0)), "inside the body");
        assert!(hit(&c, (-1.8, 0.2)), "on a lead");
        assert!(hit(&c, (0.0, 0.8)), "just beside the body");
        assert!(!hit(&c, (-1.8, 0.9)), "a corner of the extent (-2..2, -1..1)");
        assert!(!hit(&c, (1.9, -0.9)));
        // turned: the point is given around the part before its turn, so the same points hold
        c.rot = 1;
        assert!(hit(&c, (0.0, 0.0)) && !hit(&c, (-1.8, 0.9)));
        // a ground symbol: on its bars, not a step away beside them
        let g = Component { kind: Kind::Ground, rot: 0, ..c.clone() };
        assert!(hit(&g, (0.0, 0.8)) && hit(&g, (0.9, 0.6)));
        assert!(!hit(&g, (1.5, 0.5)) && !hit(&g, (0.0, 1.8)));
    }

    /// Every basic part has a drawing, and its pins end on it: a lead tip of the drawing touches each pin.
    #[test]
    fn every_basic_part_is_drawn_up_to_its_pins() {
        for kind in Kind::PALETTE.iter().copied() {
            let c = Component { refdes: "X1".into(), kind, value: "5".into(), pos: (0, 0), rot: 0, footprint: String::new(), custom: None, sim_only: false, pin_names: vec![], theta: 0.0, tc_ppm: 0.0, cth: 0.0, t_max: 0.0, zth: vec![], theta_jc: 0.0, heatsink: 0.0, sub: None, shops: Default::default(), maker: String::new(), mpn: String::new(), fields: Default::default(), dnp: false, mount: None, adapter: None, two_columns: false, contact: None};
            let shapes = component_shapes(&c);
            assert!(!shapes.is_empty(), "{kind:?}");
            for (pin, at) in kind.pins() {
                let touches = shapes.iter().any(|s| match *s {
                    Sh::L(a, b, x, y) => [(a, b), (x, y)].iter().any(|p| (p.0 - at.0 as f32).abs() < 0.01 && (p.1 - at.1 as f32).abs() < 0.01),
                    Sh::C(x, y, r) => ((x - at.0 as f32).hypot(y - at.1 as f32) - r).abs() < 0.01,
                });
                assert!(touches, "{kind:?} pin {pin} at {at:?}");
            }
        }
    }
}
