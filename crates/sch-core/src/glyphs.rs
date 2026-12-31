//! Standard bodies (JIS C 0617 / IEC 60617) for library parts that are not plain chip parts:
//! diodes, transistors, op-amps, transformers, batteries and so on.
//!
//! The pin tips stay where the box layout (`CustomSymbol::layout`) puts them, so circuits saved
//! with the box symbol keep their wiring; only the body inside the box and the leads change.

use crate::symbol_shapes::Sh::{self, C, L};
use crate::{CustomSymbol, PinGeom, SymLayout};

type P = (f32, f32);

/// Which body a part gets: the `glyph` of the part when it names one, else a guess from the part
/// name and pin names (so parts installed before the glyphs existed look right too).
pub fn body_glyph(sym: &CustomSymbol) -> Option<&'static str> {
    const KNOWN: [&str; 31] = [
        "diode", "zener", "schottky", "npn", "pnp", "nmos", "pmos", "njf", "pjf", "opamp", "transformer", "battery", "ldr", "photodiode", "shunt_reg", "led", "tvs", "tvs_bi", "ac3p", "crystal", "comparator", "motor", "buzzer",
        "switch_push", "switch_spdt", "switch_dpdt", "switch_4pdt", "bridge", "cmchoke", "triac", "scr",
    ];
    // a part with its own drawing has no standard body
    if sym.has_art() {
        return None;
    }
    if let Some(g) = KNOWN.iter().find(|g| **g == sym.glyph) {
        return Some(g);
    }
    if !sym.glyph.is_empty() {
        return None;
    }
    // saved before the glyphs existed: guess from the name and pins (the box layout stays)
    let g = sym.inferred_glyph();
    KNOWN.iter().find(|k| **k == g).copied()
}

/// A mark drawn inside the ordinary box (the box, the leads and the pin names stay): a logic gate in the middle of
/// a gate IC, the DC mark of a regulator. The glyph of the part when it names one, else a guess like `body_glyph`.
pub fn overlay_glyph(sym: &CustomSymbol) -> Option<&'static str> {
    const KNOWN: [&str; 13] = ["regulator", "gate_and", "gate_or", "gate_not", "gate_nand", "gate_nor", "gate_xor", "gate_schmitt", "gate_buffer", "ff_d", "counter", "shift_reg", "seg7"];
    if sym.has_art() {
        return None;
    }
    let g = if sym.glyph.is_empty() { sym.inferred_glyph() } else { sym.glyph.as_str() };
    KNOWN.iter().find(|k| **k == g).copied()
}

/// Does the part's pins suit the symbol `glyph` names? (When they do not, the part is drawn as a box.)
pub fn glyph_fits(glyph: &str, sym: &CustomSymbol) -> bool {
    let mut sym = sym.clone();
    sym.glyph = glyph.to_string();
    match glyph {
        "" | "box" | "regulator" | "gate_and" | "gate_or" | "gate_not" | "gate_nand" | "gate_nor" | "gate_xor" | "gate_schmitt" | "gate_buffer" | "ff_d" | "counter" | "shift_reg" | "seg7" => true,
        "capacitor" | "electrolytic" | "resistor" | "inductor" => sym.is_two_lead_glyph(),
        g => body(g, &sym.layout()).is_some(),
    }
}

/// Points of a quadratic curve from `a` to `b` bent towards `c`.
fn curve(a: P, c: P, b: P, v: &mut Vec<Sh>) {
    let n = 10;
    let at = |t: f32| ((1.0 - t) * (1.0 - t) * a.0 + 2.0 * (1.0 - t) * t * c.0 + t * t * b.0, (1.0 - t) * (1.0 - t) * a.1 + 2.0 * (1.0 - t) * t * c.1 + t * t * b.1);
    for i in 0..n {
        let (p, q) = (at(i as f32 / n as f32), at((i + 1) as f32 / n as f32));
        v.push(L(p.0, p.1, q.0, q.1));
    }
}

/// The overlay of `overlay_glyph`, centred on the origin (the middle of the box). A gate is about 1.9 wide and 1.4 high.
pub fn overlay(glyph: &str, l: &SymLayout) -> Vec<Sh> {
    let mut v = vec![];
    let bubble = |v: &mut Vec<Sh>, x: f32| v.push(C(x + 0.12, 0.0, 0.12));
    match glyph {
        "regulator" => {
            // the DC mark of IEC 60617: a solid line over a dashed one, above the row of the in and out leads
            let y = -(l.hh as f32) * 0.6;
            v.push(L(-0.8, y, 0.8, y));
            for x in [-0.8f32, -0.25, 0.3] {
                v.push(L(x, y + 0.4, x + 0.35, y + 0.4));
            }
        }
        "gate_and" | "gate_nand" => {
            let x0 = if glyph == "gate_nand" { -0.9 } else { -0.8 };
            let x1 = x0 + 1.0;
            v.extend([L(x0, -0.6, x0, 0.6), L(x0, -0.6, x1, -0.6), L(x0, 0.6, x1, 0.6)]);
            for i in 0..10 {
                let (a, b) = (std::f32::consts::PI * (i as f32 / 10.0 - 0.5), std::f32::consts::PI * ((i + 1) as f32 / 10.0 - 0.5));
                v.push(L(x1 + 0.6 * a.cos(), 0.6 * a.sin(), x1 + 0.6 * b.cos(), 0.6 * b.sin()));
            }
            if glyph == "gate_nand" {
                bubble(&mut v, x1 + 0.6);
            }
        }
        "gate_or" | "gate_nor" | "gate_xor" => {
            let dx = if glyph == "gate_nor" { -0.1 } else { 0.0 };
            // the back curves, the two sides running to the point
            curve((-0.8 + dx, -0.6), (-0.4 + dx, 0.0), (-0.8 + dx, 0.6), &mut v);
            curve((-0.8 + dx, -0.6), (0.1 + dx, -0.6), (0.7 + dx, 0.0), &mut v);
            curve((-0.8 + dx, 0.6), (0.1 + dx, 0.6), (0.7 + dx, 0.0), &mut v);
            if glyph == "gate_xor" {
                curve((-1.0 + dx, -0.6), (-0.6 + dx, 0.0), (-1.0 + dx, 0.6), &mut v);
            }
            if glyph == "gate_nor" {
                bubble(&mut v, 0.7 + dx);
            }
        }
        "gate_not" | "gate_schmitt" | "gate_buffer" => {
            let dx = if glyph == "gate_buffer" { 0.0 } else { -0.1 };
            v.extend([L(-0.7 + dx, -0.6, -0.7 + dx, 0.6), L(-0.7 + dx, -0.6, 0.6 + dx, 0.0), L(-0.7 + dx, 0.6, 0.6 + dx, 0.0)]);
            if glyph != "gate_buffer" {
                bubble(&mut v, 0.6 + dx);
            }
            if glyph == "gate_schmitt" {
                // the hysteresis loop inside the triangle
                v.extend([L(-0.5, 0.2, -0.1, 0.2), L(-0.1, 0.2, -0.1, -0.2), L(-0.1, -0.2, 0.2, -0.2), L(-0.3, 0.2, -0.3, -0.2), L(-0.3, -0.2, -0.5, -0.2)]);
            }
        }
        _ => {}
    }
    // flip-flop, counter, shift register: a small block with the clock wedge (a triangle on the left edge), and what the
    // part does inside it: nothing more for a flip-flop, a rising staircase for a counter, an arrow for a shift register
    if glyph == "seg7" {
        for (a, b) in seg7_segments() {
            v.push(L(a.0, a.1, b.0, b.1));
        }
    }
    if matches!(glyph, "ff_d" | "counter" | "shift_reg") {
        let (x, y) = (0.7f32, 0.8f32);
        v.extend([L(-x, -y, x, -y), L(x, -y, x, y), L(x, y, -x, y), L(-x, y, -x, -y)]);
        v.extend([L(-x, 0.25, -x + 0.35, 0.5), L(-x + 0.35, 0.5, -x, 0.75)]);
        match glyph {
            "counter" => v.extend([L(-0.1, 0.55, 0.15, 0.55), L(0.15, 0.55, 0.15, 0.2), L(0.15, 0.2, 0.4, 0.2), L(0.4, 0.2, 0.4, -0.15), L(0.4, -0.15, 0.55, -0.15), L(0.55, -0.15, 0.55, -0.5)]),
            "shift_reg" => v.extend(arrow((-0.2, -0.35), (0.5, -0.35))),
            _ => {}
        }
    }
    if glyph.starts_with("gate_") {
        // drawn 1.6 wide above; a little larger reads better and still clears the pin names at the sides
        const K: f32 = 1.2;
        for s in &mut v {
            *s = match *s {
                L(a, b, c, d) => L(a * K, b * K, c * K, d * K),
                C(x, y, r) => C(x * K, y * K, r * K),
            };
        }
    }
    v
}

/// The segments a, b, c, d, e, f, g and the point dp of a 7-segment display, as line ends around the middle of the box (y down):
/// a figure eight 1.1 wide and 2.4 high, leaning a little as the displays do, and the point at the bottom right.
pub fn seg7_segments() -> [((f32, f32), (f32, f32)); 8] {
    let (w, h, lean) = (0.55f32, 1.2f32, 0.16f32);
    // x of a point at height y, leant to the right towards the top
    let p = |x: f32, y: f32| (x - lean * y / h, y);
    [
        (p(-w, -h), p(w, -h)),
        (p(w, -h), p(w, 0.0)),
        (p(w, 0.0), p(w, h)),
        (p(-w, h), p(w, h)),
        (p(-w, 0.0), p(-w, h)),
        (p(-w, -h), p(-w, 0.0)),
        (p(-w, 0.0), p(w, 0.0)),
        (p(w + 0.25, h), p(w + 0.3, h)),
    ]
}

/// Does a chip resistor from the library stand for a thermistor / RTD (a slash is added to the resistor)?
pub fn is_thermistor(sym: &CustomSymbol) -> bool {
    sym.glyph == "resistor" && (sym.name.starts_with("NTC") || sym.name.starts_with("PTC") || sym.name.starts_with("PT100") || sym.name.starts_with("PT1000"))
}

/// The slash drawn over the resistor of a thermistor (the foot marks "changes with temperature").
pub fn thermistor_mark() -> Vec<Sh> {
    vec![L(-1.2, 0.9, -0.6, 0.9), L(-0.6, 0.9, 0.7, -0.9)]
}

fn pt(p: &PinGeom) -> P {
    (p.tip.0 as f32, p.tip.1 as f32)
}

fn find<'a>(l: &'a SymLayout, names: &[&str]) -> Option<&'a PinGeom> {
    l.pins.iter().find(|p| names.iter().any(|n| p.name.eq_ignore_ascii_case(n)))
}

/// A changeover contact: the common contact `com` on one side, `a` and `b` on the other, the lever resting on `a`. The lines and
/// the middle of the lever (where a dashed line joins the levers of a switch with two poles).
fn changeover(com: P, a: P, b: P) -> (Vec<Sh>, P) {
    let s = if a.0 >= com.0 { 1.0 } else { -1.0 };
    let (cc, ca, cb) = ((-0.7 * s, com.1), (0.7 * s, a.1), (0.7 * s, b.1));
    let mut v = vec![L(com.0, com.1, cc.0, cc.1), L(a.0, a.1, ca.0, ca.1), L(b.0, b.1, cb.0, cb.1)];
    v.extend([C(cc.0, cc.1, 0.12), C(ca.0, ca.1, 0.12), C(cb.0, cb.1, 0.12)]);
    let tip = (ca.0 - 0.15 * s, ca.1 + 0.1 * (cc.1 - ca.1).signum());
    v.push(L(cc.0, cc.1, tip.0, tip.1));
    (v, ((cc.0 + tip.0) / 2.0, (cc.1 + tip.1) / 2.0))
}

/// Two barbs of an arrow head whose tip is at `t` and which points along `d` (unit).
fn arrow_head(t: P, d: P) -> Vec<Sh> {
    let n = (-d.1, d.0);
    let (b, w) = (0.4, 0.22);
    let base = (t.0 - d.0 * b, t.1 - d.1 * b);
    vec![L(t.0, t.1, base.0 + n.0 * w, base.1 + n.1 * w), L(t.0, t.1, base.0 - n.0 * w, base.1 - n.1 * w)]
}

/// An arrow from `a` to `b` (shaft and head).
fn arrow(a: P, b: P) -> Vec<Sh> {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let len = (dx * dx + dy * dy).sqrt().max(1e-6);
    let mut v = vec![L(a.0, a.1, b.0, b.1)];
    v.extend(arrow_head(b, (dx / len, dy / len)));
    v
}

/// The two light arrows pointing at a body (a photo sensor), from the upper left.
fn light_in() -> Vec<Sh> {
    let mut v = arrow((-1.5, -2.0), (-0.7, -1.0));
    v.extend(arrow((-0.6, -2.2), (0.2, -1.2)));
    v
}

/// The diode triangle and bar between the anode lead and the cathode lead, mirrored by `s` (+1 = cathode on the right).
fn diode_shapes(a: P, k: P, s: f32, hooks: &str) -> Vec<Sh> {
    let mut v = vec![
        L(a.0, a.1, -0.6 * s, 0.0),
        L(0.6 * s, 0.0, k.0, k.1),
        L(-0.6 * s, -0.6, -0.6 * s, 0.6),
        L(-0.6 * s, -0.6, 0.6 * s, 0.0),
        L(-0.6 * s, 0.6, 0.6 * s, 0.0),
        L(0.6 * s, -0.6, 0.6 * s, 0.6),
    ];
    match hooks {
        // zener: both ends of the bar bend away, like a "Z"
        "zener" => v.extend([L(0.6 * s, -0.6, 0.25 * s, -0.85), L(0.6 * s, 0.6, 0.95 * s, 0.85)]),
        // schottky: both ends bend at right angles, like an "S"
        "schottky" => v.extend([
            L(0.6 * s, -0.6, 0.25 * s, -0.6),
            L(0.25 * s, -0.6, 0.25 * s, -0.85),
            L(0.6 * s, 0.6, 0.95 * s, 0.6),
            L(0.95 * s, 0.6, 0.95 * s, 0.85),
        ]),
        _ => {}
    }
    v
}

/// The shapes of the standard symbol, leads included. None when the pins do not fit the symbol (the box is used then).
pub fn body(glyph: &str, l: &SymLayout) -> Option<Vec<Sh>> {
    // compact transistors (tips 2 grid steps from the centre): draw the full-size symbol for tips
    // scaled up by 1/F, then scale everything down, so the leads still end on the real tips
    const F: f32 = 0.62;
    if l.hh == 0 && l.hw == 0 && matches!(glyph, "npn" | "pnp" | "nmos" | "pmos") {
        let big = SymLayout {
            hw: 0,
            hh: 0,
            pins: l
                .pins
                .iter()
                .map(|p| PinGeom { number: p.number.clone(), name: p.name.clone(), side: p.side, tip: ((p.tip.0 as f32 / F).round() as i32, (p.tip.1 as f32 / F).round() as i32), edge: p.edge })
                .collect(),
        };
        return body_full(glyph, &big).map(|v| {
            v.into_iter()
                .map(|s| match s {
                    L(a, b, c, d) => L(a * F, b * F, c * F, d * F),
                    C(x, y, r) => C(x * F, y * F, r * F),
                })
                .collect()
        });
    }
    body_full(glyph, l)
}

fn body_full(glyph: &str, l: &SymLayout) -> Option<Vec<Sh>> {
    match glyph {
        "diode" | "zener" | "schottky" | "tvs" => {
            let (a, k) = (find(l, &["A", "1"])?, find(l, &["K", "2"])?);
            let (a, k) = (pt(a), pt(k));
            let s = if k.0 >= a.0 { 1.0 } else { -1.0 };
            Some(diode_shapes(a, k, s, glyph))
        }
        // a bidirectional TVS: two triangles point to one bar in the middle (it breaks down either way); the pins have no
        // polarity, so the first pin is on the left whichever its name
        "tvs_bi" => {
            let (a, k) = (find(l, &["A", "1"])?, find(l, &["K", "2"])?);
            let (a, k) = (pt(a), pt(k));
            let s = if k.0 >= a.0 { 1.0 } else { -1.0 };
            let w = 1.1 * s;
            Some(vec![
                L(a.0, a.1, -w, 0.0),
                L(w, 0.0, k.0, k.1),
                L(-w, -0.55, -w, 0.55),
                L(-w, -0.55, 0.0, 0.0),
                L(-w, 0.55, 0.0, 0.0),
                L(w, -0.55, w, 0.55),
                L(w, -0.55, 0.0, 0.0),
                L(w, 0.55, 0.0, 0.0),
                L(0.0, -0.6, 0.0, 0.6),
                L(0.0, -0.6, -0.3 * s, -0.8),
                L(0.0, 0.6, 0.3 * s, 0.8),
            ])
        }
        // a library LED: the diode and the two light arrows going out, as the built-in LED draws them
        "led" => {
            let (a, k) = (pt(find(l, &["A", "1"])?), pt(find(l, &["K", "2"])?));
            let s = if k.0 >= a.0 { 1.0 } else { -1.0 };
            let mut v = diode_shapes(a, k, s, "diode");
            v.extend([L(0., -0.9, 0.6, -1.5), L(0.6, -0.9, 1.2, -1.5)]);
            v.extend(led_arrow_heads());
            Some(v)
        }
        "photodiode" => {
            let (a, k) = (pt(find(l, &["A"])?), pt(find(l, &["K"])?));
            let s = if k.0 >= a.0 { 1.0 } else { -1.0 };
            let mut v = diode_shapes(a, k, s, "diode");
            v.extend(light_in());
            if let Some(p) = find(l, &["L", "LIGHT", "IRRAD"]) {
                let t = pt(p);
                v.push(L(t.0, t.1, 0.0, 1.0));
            }
            Some(v)
        }
        "npn" | "pnp" => {
            let (b, c, e) = (pt(find(l, &["B"])?), pt(find(l, &["C"])?), pt(find(l, &["E"])?));
            // collector side of the symbol is where the C pin is (up or down)
            let k = if c.1 < e.1 { 1.0 } else { -1.0 };
            let mut v = vec![
                C(-0.1, 0.0, 1.55),
                L(b.0, b.1, -0.6, 0.0),
                L(-0.6, -1.0, -0.6, 1.0),
                L(-0.6, -0.4 * k, 0.0, -1.2 * k),
                L(0.0, -1.2 * k, c.0, c.1),
                L(-0.6, 0.4 * k, 0.0, 1.2 * k),
                L(0.0, 1.2 * k, e.0, e.1),
            ];
            // the emitter arrow: out of the base for NPN, into the base for PNP
            let (p0, p1) = ((-0.6, 0.4 * k), (0.0, 1.2 * k));
            let d = (0.6f32 / 1.0, 0.8 * k);
            let len = (d.0 * d.0 + d.1 * d.1).sqrt();
            let u = (d.0 / len, d.1 / len);
            if glyph == "npn" {
                let t = (p0.0 + (p1.0 - p0.0) * 0.8, p0.1 + (p1.1 - p0.1) * 0.8);
                v.extend(arrow_head(t, u));
            } else {
                let t = (p0.0 + (p1.0 - p0.0) * 0.3, p0.1 + (p1.1 - p0.1) * 0.3);
                v.extend(arrow_head(t, (-u.0, -u.1)));
            }
            Some(v)
        }
        "nmos" | "pmos" => {
            let (g, d, s) = (pt(find(l, &["G"])?), pt(find(l, &["D"])?), pt(find(l, &["S"])?));
            // template has the drain above; flip when the D pin is below
            let k = if d.1 < s.1 { 1.0 } else { -1.0 };
            let mut v = vec![
                L(g.0, g.1, -0.9, 0.0),
                L(-0.9, -1.0, -0.9, 1.0),
                // channel, drawn in three pieces
                L(-0.4, -k, -0.4, -0.6 * k),
                L(-0.4, -0.2, -0.4, 0.2),
                L(-0.4, 0.6 * k, -0.4, 1.0 * k),
                L(-0.4, -0.8 * k, 0.0, -0.8 * k),
                L(0.0, -0.8 * k, d.0, d.1),
                L(-0.4, 0.8 * k, 0.0, 0.8 * k),
                L(0.0, 0.8 * k, s.0, s.1),
                // body tied to the source
                L(-0.4, 0.0, 0.0, 0.0),
                L(0.0, 0.0, 0.0, 0.8 * k),
            ];
            // body arrow: towards the channel for N, away from it for P
            if glyph == "nmos" {
                v.extend(arrow_head((-0.4, 0.0), (-1.0, 0.0)));
            } else {
                v.extend(arrow_head((-0.05, 0.0), (1.0, 0.0)));
            }
            Some(v)
        }
        "njf" | "pjf" => {
            // a junction FET: one unbroken channel bar, drain and source off its ends, the gate straight into its middle
            // with the arrow into the channel for N, out of it for P
            let (g, d, s) = (pt(find(l, &["G"])?), pt(find(l, &["D"])?), pt(find(l, &["S"])?));
            let k = if d.1 < s.1 { 1.0 } else { -1.0 };
            let mut v = vec![
                L(g.0, g.1, -0.9, 0.0),
                L(-0.9, 0.0, -0.4, 0.0),
                L(-0.4, -1.0, -0.4, 1.0),
                L(-0.4, -0.8 * k, 0.0, -0.8 * k),
                L(0.0, -0.8 * k, d.0, d.1),
                L(-0.4, 0.8 * k, 0.0, 0.8 * k),
                L(0.0, 0.8 * k, s.0, s.1),
            ];
            if glyph == "njf" {
                v.extend(arrow_head((-0.4, 0.0), (1.0, 0.0)));
            } else {
                v.extend(arrow_head((-0.85, 0.0), (-1.0, 0.0)));
            }
            Some(v)
        }
        "opamp" | "comparator" => {
            let out = pt(find(l, &["OUT"])?);
            let plus = find(l, &["IN+"])?;
            let minus = find(l, &["IN-"])?;
            let (pp, mp) = (pt(plus), pt(minus));
            let mut v = vec![
                L(-2.0, -2.0, -2.0, 2.0),
                L(-2.0, -2.0, 2.0, 0.0),
                L(-2.0, 2.0, 2.0, 0.0),
                L(2.0, 0.0, out.0, out.1),
                L(pp.0, pp.1, -2.0, pp.1),
                L(mp.0, mp.1, -2.0, mp.1),
                // + and - marks inside, next to the inputs
                L(-1.6, pp.1, -1.0, pp.1),
                L(-1.3, pp.1 - 0.3, -1.3, pp.1 + 0.3),
                L(-1.6, mp.1, -1.0, mp.1),
            ];
            if glyph == "comparator" {
                // a step (the output jumps between two levels) near the output
                v.extend([L(-0.2, 0.45, 0.3, 0.45), L(0.3, 0.45, 0.3, -0.45), L(0.3, -0.45, 0.8, -0.45)]);
            }
            for p in &l.pins {
                // power pins come in from the top and bottom edges of the triangle
                let t = pt(p);
                if t.0.abs() < 0.5 && t.1.abs() > 2.5 {
                    v.push(L(t.0, t.1, 0.0, t.1.signum() * 1.0));
                }
            }
            Some(v)
        }
        "shunt_reg" => {
            // TL431: a zener-like diode with the reference lead on the bar
            let (c, r, a) = (pt(find(l, &["CATHODE", "K"])?), pt(find(l, &["REF", "R"])?), pt(find(l, &["ANODE", "A"])?));
            Some(vec![
                L(c.0, c.1, 0.0, -0.6),
                L(a.0, a.1, 0.0, 0.6),
                L(-0.6, 0.6, 0.6, 0.6),
                L(-0.6, 0.6, 0.0, -0.6),
                L(0.6, 0.6, 0.0, -0.6),
                L(-0.6, -0.6, 0.6, -0.6),
                L(-0.6, -0.6, -0.9, -0.85),
                L(0.6, -0.6, 0.9, -0.35),
                L(r.0, r.1, -1.2, r.1),
                L(-1.2, r.1, -1.2, -0.6),
                L(-1.2, -0.6, -0.6, -0.6),
            ])
        }
        "triac" => {
            // a triac: two diodes head to tail between the bars of MT2 (top) and MT1 (bottom), the gate from the left into
            // the MT1 side
            let (m2, gt, m1) = (pt(find(l, &["MT2", "T2", "A2"])?), pt(find(l, &["G", "GATE"])?), pt(find(l, &["MT1", "T1", "A1"])?));
            Some(vec![
                L(m2.0, m2.1, 0.0, -0.6),
                L(m1.0, m1.1, 0.0, 0.6),
                L(-0.7, -0.6, 0.7, -0.6),
                L(-0.7, 0.6, 0.7, 0.6),
                L(-0.7, -0.6, -0.35, 0.6),
                L(0.0, -0.6, -0.35, 0.6),
                L(0.0, 0.6, 0.35, -0.6),
                L(0.7, 0.6, 0.35, -0.6),
                L(gt.0, gt.1, -1.2, gt.1),
                L(-1.2, gt.1, -1.2, 1.0),
                L(-1.2, 1.0, -0.6, 0.6),
            ])
        }
        "scr" => {
            // a thyristor: a diode from the anode (top) to the cathode's bar (bottom), the gate from the left into the bar's end
            let (a, gt, k) = (pt(find(l, &["A", "ANODE"])?), pt(find(l, &["G", "GATE"])?), pt(find(l, &["K", "CATHODE"])?));
            Some(vec![
                L(a.0, a.1, 0.0, -0.6),
                L(k.0, k.1, 0.0, 0.6),
                L(-0.6, -0.6, 0.6, -0.6),
                L(-0.6, -0.6, 0.0, 0.6),
                L(0.6, -0.6, 0.0, 0.6),
                L(-0.6, 0.6, 0.6, 0.6),
                L(gt.0, gt.1, -1.2, gt.1),
                L(-1.2, gt.1, -1.2, 1.0),
                L(-1.2, 1.0, -0.4, 0.6),
            ])
        }
        "transformer" => {
            let (p1, p2, s1, s2) = (pt(find(l, &["P1"])?), pt(find(l, &["P2"])?), pt(find(l, &["S1"])?), pt(find(l, &["S2"])?));
            let mut v = vec![];
            // each winding: three half-circle bumps between its two leads
            for (top, bottom, x, bulge) in [(p1, p2, -2.0f32, -1.0f32), (s1, s2, 2.0, 1.0)] {
                v.push(L(top.0, top.1, x, top.1));
                v.push(L(bottom.0, bottom.1, x, bottom.1));
                let (y0, y1) = (top.1.min(bottom.1), top.1.max(bottom.1));
                let n = 3;
                let r = (y1 - y0) / (2.0 * n as f32);
                for i in 0..n {
                    let cy = y0 + r * (2 * i + 1) as f32;
                    let m = 10;
                    for j in 0..m {
                        let (a0, a1) = (std::f32::consts::PI * (j as f32 / m as f32 - 0.5), std::f32::consts::PI * ((j + 1) as f32 / m as f32 - 0.5));
                        v.push(L(x + bulge * r * a0.cos(), cy + r * a0.sin(), x + bulge * r * a1.cos(), cy + r * a1.sin()));
                    }
                }
            }
            // iron core: two lines between the windings
            v.push(L(-0.15, -1.3, -0.15, 1.3));
            v.push(L(0.15, -1.3, 0.15, 1.3));
            Some(v)
        }
        "cmchoke" => {
            // a common-mode choke: two windings one above the other on one core (two lines between them), each from its
            // left lead A1 / B1 to its right lead A2 / B2, with the dots at A1 and B1 (the windings' same-direction ends)
            let (a1, a2, b1, b2) = (pt(find(l, &["A1"])?), pt(find(l, &["A2"])?), pt(find(l, &["B1"])?), pt(find(l, &["B2"])?));
            // the windings end one grid step inside the lead tips (the leads are one step long)
            let (x0, x1) = (a1.0 + 1.0, a2.0 - 1.0);
            let mut v = vec![];
            // `out`: away from the core (up for the upper winding); the bumps face the core, the dots sit outside
            for (left, right, y, out) in [(a1, a2, a1.1.min(b1.1), -1.0f32), (b1, b2, a1.1.max(b1.1), 1.0)] {
                v.push(L(left.0, left.1, x0, left.1));
                v.push(L(right.0, right.1, x1, right.1));
                let n = 4;
                let r = (x1 - x0) / (2.0 * n as f32);
                for i in 0..n {
                    let cx = x0 + r * (2 * i + 1) as f32;
                    let m = 10;
                    for j in 0..m {
                        let (t0, t1) = (std::f32::consts::PI * j as f32 / m as f32, std::f32::consts::PI * (j + 1) as f32 / m as f32);
                        v.push(L(cx - r * t0.cos(), y - out * r * t0.sin(), cx - r * t1.cos(), y - out * r * t1.sin()));
                    }
                }
                // the dot over the winding's left end, on the side away from the core (the pin number sits further out, over
                // the lead)
                v.push(C(x0 + 0.2, y + out * 0.3, 0.1));
            }
            let mid = (a1.1 + b1.1) / 2.0;
            v.push(L(x0, mid - 0.15, x1, mid - 0.15));
            v.push(L(x0, mid + 0.15, x1, mid + 0.15));
            Some(v)
        }
        "crystal" => {
            // two parallel plates with a long rectangle between them (JIS C 0617 / IEC 60617); the leads are X1/X2 (or 1/2 of a
            // two-pin crystal); the case pins of a four-pin part (named GND) hang below on a bar
            let two = l.pins.len() == 2;
            let (a, b) = if two { (pt(find(l, &["1"])?), pt(find(l, &["2"])?)) } else { (pt(find(l, &["X1"])?), pt(find(l, &["X2"])?)) };
            let s = if b.0 >= a.0 { 1.0 } else { -1.0 };
            let mut v = vec![
                L(a.0, a.1, -0.5 * s, 0.0),
                L(b.0, b.1, 0.5 * s, 0.0),
                // the plates
                L(-0.5 * s, -0.9, -0.5 * s, 0.9),
                L(0.5 * s, -0.9, 0.5 * s, 0.9),
                // the crystal between them
                L(-0.25, -0.7, 0.25, -0.7),
                L(0.25, -0.7, 0.25, 0.7),
                L(0.25, 0.7, -0.25, 0.7),
                L(-0.25, 0.7, -0.25, -0.7),
            ];
            let case: Vec<P> = l.pins.iter().filter(|p| p.name.eq_ignore_ascii_case("GND")).map(pt).collect();
            if !two && !case.is_empty() {
                let bar = 1.5f32;
                for c in &case {
                    v.push(L(c.0, c.1, c.0, bar));
                }
                let (x0, x1) = case.iter().fold((f32::MAX, f32::MIN), |m, c| (m.0.min(c.0), m.1.max(c.0)));
                v.push(L(x0, bar, x1, bar));
            }
            Some(v)
        }
        "buzzer" => {
            // a half circle standing on its flat side (JIS C 0617 / IEC 60617), the leads up from the pins to the flat side,
            // a small + beside the plus lead
            let (plus, minus) = (pt(find(l, &["+"])?), pt(find(l, &["-"])?));
            let base = 0.4f32;
            let half = (plus.0.abs().max(minus.0.abs()) + 0.4).max(1.0);
            let mut v = vec![L(-half, base, half, base), L(plus.0, plus.1, plus.0, base), L(minus.0, minus.1, minus.0, base)];
            let n = 16;
            let at = |j: usize| {
                let a = std::f32::consts::PI * j as f32 / n as f32;
                (-half * a.cos(), base - half * a.sin())
            };
            for j in 0..n {
                let (p, q) = (at(j), at(j + 1));
                v.push(L(p.0, p.1, q.0, q.1));
            }
            let s = if plus.0 <= minus.0 { -1.0 } else { 1.0 };
            let (x, y) = (plus.0 + 0.45 * s, base + 0.5);
            v.push(L(x - 0.25, y, x + 0.25, y));
            v.push(L(x, y - 0.25, x, y + 0.25));
            Some(v)
        }
        "switch_push" => {
            // two contacts and the bar above them that the button pushes down (JIS C 0617: a make contact with a push button)
            let (a, b) = (pt(l.pins.first()?), pt(l.pins.get(1)?));
            let (ca, cb) = ((a.0.signum() * 0.7, 0.0), (b.0.signum() * 0.7, 0.0));
            let mut v = vec![L(a.0, a.1, ca.0, ca.1), L(b.0, b.1, cb.0, cb.1), C(ca.0, ca.1, 0.12), C(cb.0, cb.1, 0.12)];
            v.extend([L(-0.8, -0.55, 0.8, -0.55), L(0.0, -0.55, 0.0, -1.2), L(-0.4, -1.2, 0.4, -1.2)]);
            Some(v)
        }
        "switch_spdt" => {
            // the common contact on one side, A and B on the other, the lever resting on A (`live_logic` draws where it is)
            let (com, a, b) = (pt(find(l, &["COM"])?), pt(find(l, &["A"])?), pt(find(l, &["B"])?));
            Some(changeover(com, a, b).0)
        }
        "switch_dpdt" | "switch_4pdt" => {
            // two (four) changeover contacts (COM1 A1 B1, COM2 A2 B2, ...) whose levers move together: a dashed line joins them
            let pole = |n: usize| -> Option<(Vec<Sh>, P)> {
                let (com, a, b) = (find(l, &[&format!("COM{n}")])?, find(l, &[&format!("A{n}")])?, find(l, &[&format!("B{n}")])?);
                Some(changeover(pt(com), pt(a), pt(b)))
            };
            let poles = if glyph == "switch_4pdt" { 4 } else { 2 };
            let mut v = vec![];
            let mut mids = vec![];
            for n in 1..=poles {
                let (s, m) = pole(n)?;
                v.extend(s);
                mids.push(m);
            }
            let (m1, m2) = (mids[0], mids[poles - 1]);
            let (dy, n) = (m2.1 - m1.1, 7 + 6 * (poles - 2));
            for k in (0..n).step_by(2) {
                let (t0, t1) = (k as f32 / n as f32, (k + 1) as f32 / n as f32);
                v.push(L(m1.0, m1.1 + dy * t0, m1.0, m1.1 + dy * t1));
            }
            Some(v)
        }
        "battery" => {
            let (plus, minus) = (pt(find(l, &["+"])?), pt(find(l, &["-"])?));
            let s = if plus.0 >= minus.0 { 1.0 } else { -1.0 };
            Some(vec![
                L(plus.0, plus.1, 0.3 * s, 0.0),
                L(minus.0, minus.1, -0.3 * s, 0.0),
                // long plate = plus, short plate = minus
                L(0.3 * s, -0.9, 0.3 * s, 0.9),
                L(-0.3 * s, -0.45, -0.3 * s, 0.45),
                // a small + beside the plus lead
                L(0.9 * s, -0.8, 1.5 * s, -0.8),
                L(1.2 * s, -1.1, 1.2 * s, -0.5),
            ])
        }
        "ac3p" => {
            // three AC sources (circles with a sine wave, 120 degrees apart) joined at the neutral N: one per phase pin
            let (a, b, c, n) = (pt(find(l, &["A"])?), pt(find(l, &["B"])?), pt(find(l, &["C"])?), pt(find(l, &["N"])?));
            let (cx, r, bus) = (1.0f32, 0.9f32, -1.5f32);
            let mut v = vec![];
            for (tip, phase) in [(a, 0.0f32), (b, -120.0), (c, -240.0)] {
                let y = tip.1;
                v.push(C(cx, y, r));
                v.push(L(tip.0, y, cx + r, y));
                v.push(L(cx - r, y, bus, y));
                let m = 12;
                let at = |j: usize| {
                    let t = j as f32 / m as f32;
                    (cx - 0.6 + 1.2 * t, y - 0.35 * (std::f32::consts::TAU * t + phase.to_radians()).sin())
                };
                for j in 0..m {
                    let (p, q) = (at(j), at(j + 1));
                    v.push(L(p.0, p.1, q.0, q.1));
                }
            }
            // neutral: a bus joining the three sources, and the N lead down from its lower end
            v.push(L(bus, a.1, bus, c.1 + 1.0));
            v.push(L(n.0, n.1, n.0, c.1 + 1.0));
            v.push(L(n.0, c.1 + 1.0, bus, c.1 + 1.0));
            Some(v)
        }
        "bridge" => {
            // a bridge rectifier: four diodes on the sides of a diamond, the AC leads at its left and right corners, + at
            // the top (the two cathodes meet there) and - at the bottom (the two anodes)
            let (ac1, ac2, plus, minus) = (pt(find(l, &["AC1", "~1"])?), pt(find(l, &["AC2", "~2"])?), pt(find(l, &["+"])?), pt(find(l, &["-"])?));
            let r = 2.0f32;
            let (w, e, n, s) = ((-r, 0.0), (r, 0.0), (0.0, -r), (0.0, r));
            let mut v = vec![L(ac1.0, ac1.1, w.0, w.1), L(ac2.0, ac2.1, e.0, e.1), L(plus.0, plus.1, n.0, n.1), L(minus.0, minus.1, s.0, s.1)];
            // anode -> cathode: each AC corner up to +, - up to each AC corner
            for (a, k) in [(w, n), (e, n), (s, w), (s, e)] {
                let len = ((k.0 - a.0).powi(2) + (k.1 - a.1).powi(2)).sqrt();
                let u = ((k.0 - a.0) / len, (k.1 - a.1) / len);
                let q = (-u.1, u.0);
                let m = ((a.0 + k.0) / 2.0, (a.1 + k.1) / 2.0);
                let (d, h) = (0.35f32, 0.4f32);
                let (b0, b1) = ((m.0 - u.0 * d, m.1 - u.1 * d), (m.0 + u.0 * d, m.1 + u.1 * d));
                v.extend([
                    L(a.0, a.1, b0.0, b0.1),
                    L(b1.0, b1.1, k.0, k.1),
                    L(b0.0 + q.0 * h, b0.1 + q.1 * h, b0.0 - q.0 * h, b0.1 - q.1 * h),
                    L(b0.0 + q.0 * h, b0.1 + q.1 * h, b1.0, b1.1),
                    L(b0.0 - q.0 * h, b0.1 - q.1 * h, b1.0, b1.1),
                    L(b1.0 + q.0 * h, b1.1 + q.1 * h, b1.0 - q.0 * h, b1.1 - q.1 * h),
                ]);
            }
            Some(v)
        }
        "motor" => {
            // a circle with an M; the leads run from the pins to the circle (the speed pin SPD is the shaft)
            let r = 1.1f32;
            let edge = |p: P| {
                let len = (p.0 * p.0 + p.1 * p.1).sqrt().max(1e-3);
                (p.0 / len * r, p.1 / len * r)
            };
            let mut v = vec![C(0.0, 0.0, r), L(-0.45, 0.45, -0.45, -0.45), L(-0.45, -0.45, 0.0, 0.1), L(0.0, 0.1, 0.45, -0.45), L(0.45, -0.45, 0.45, 0.45)];
            for names in [&["+"][..], &["-"][..], &["SPD"][..]] {
                if let Some(g) = find(l, names) {
                    let (t, e) = (pt(g), edge(pt(g)));
                    v.push(L(t.0, t.1, e.0, e.1));
                } else if names[0] != "SPD" {
                    return None;
                }
            }
            Some(v)
        }
        "ldr" => {
            let (a, b) = (pt(find(l, &["A"])?), pt(find(l, &["B"])?));
            let mut v = vec![
                L(a.0, a.1, -1.2, 0.0),
                L(1.2, 0.0, b.0, b.1),
                L(-1.2, -0.5, 1.2, -0.5),
                L(-1.2, 0.5, 1.2, 0.5),
                L(-1.2, -0.5, -1.2, 0.5),
                L(1.2, -0.5, 1.2, 0.5),
            ];
            v.extend(light_in());
            if let Some(p) = find(l, &["L", "LIGHT"]) {
                let t = pt(p);
                v.push(L(t.0, t.1, 0.0, 0.5));
            }
            Some(v)
        }
        _ => None,
    }
}

/// The symbol of a part as line segments in grid units (leads included), for the preview in the part form:
/// the standard symbol when the part has one, the basic capacitor / resistor / inductor for a chip part,
/// else the box with its pins.
pub fn symbol_lines(sym: &CustomSymbol) -> Vec<([f32; 2], [f32; 2])> {
    use crate::symbol_shapes::symbol;
    let l = sym.layout();
    let mut out: Vec<([f32; 2], [f32; 2])> = vec![];
    let mut add = |shapes: Vec<Sh>| {
        for s in shapes {
            match s {
                L(a, b, c, d) => out.push(([a, b], [c, d])),
                C(x, y, r) => {
                    let n = 24;
                    for i in 0..n {
                        let (t0, t1) = (std::f32::consts::TAU * i as f32 / n as f32, std::f32::consts::TAU * (i + 1) as f32 / n as f32);
                        out.push(([x + r * t0.cos(), y + r * t0.sin()], [x + r * t1.cos(), y + r * t1.sin()]));
                    }
                }
            }
        }
    };
    if let Some(shapes) = body_glyph(sym).and_then(|g| body(g, &l)) {
        add(shapes);
        return out;
    }
    if sym.is_two_lead_glyph() {
        let kind = match sym.glyph.as_str() {
            "capacitor" | "electrolytic" => crate::Kind::Capacitor,
            "resistor" => crate::Kind::Resistor,
            _ => crate::Kind::Inductor,
        };
        add(symbol(kind));
        return out;
    }
    if sym.has_art() {
        add(crate::symbol_shapes::art_body(sym, &l));
        return out;
    }
    let (hw, hh) = (l.hw as f32, l.hh as f32);
    add(vec![L(-hw, -hh, hw, -hh), L(hw, -hh, hw, hh), L(hw, hh, -hw, hh), L(-hw, hh, -hw, -hh)]);
    add(l.pins.iter().map(|p| L(p.tip.0 as f32, p.tip.1 as f32, p.edge.0 as f32, p.edge.1 as f32)).collect());
    if let Some(g) = overlay_glyph(sym) {
        add(overlay(g, &l));
    }
    out
}

/// The pin names of a part's symbol with the point each one is drawn at (for the preview).
pub fn symbol_pin_labels(sym: &CustomSymbol) -> Vec<(String, [f32; 2])> {
    sym.layout().pins.iter().map(|p| (p.name.clone(), [p.tip.0 as f32, p.tip.1 as f32 - 0.2])).collect()
}

/// Extra marks for the basic LED: arrow heads on the two light rays.
pub fn led_arrow_heads() -> Vec<Sh> {
    let mut v = arrow_head((0.6, -1.5), (0.707, -0.707));
    v.extend(arrow_head((1.2, -1.5), (0.707, -0.707)));
    v
}
