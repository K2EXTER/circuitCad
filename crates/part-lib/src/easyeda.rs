//! EasyEDA (Standard edition) files: the symbol and the footprint of a part, from the JSON the program itself writes ("EasyEDA
//! Source"). Only a file the user has saved is read: nothing is fetched by a part number and nothing is bundled, since the site's
//! terms allow a person's own ordinary use and forbid automatic collection (`docs/integration-policy.md`).
//!
//! The format (docs.easyeda.com, "EasyEDA Document Format"): a document has a `head` (the origin and the fields of the part) and
//! `shape`, a list of strings. `~` parts the fields of one, `^^` the pieces of a pin, `#@$` the shapes inside a placed part (`LIB`) and
//! `` ` `` its own fields. One unit is 10 mil (0.254 mm) and y goes down. What is read becomes the same [`KicadSymbol`] and
//! [`KicadFootprint`] as KiCad's files give, so the rest of the way to a part is one.

use crate::kicad::{KicadFootprint, KicadPackage, KicadSymbol};
use crate::kicad_art::{ArtPin, Drawing, Raw};
use crate::PinDef;
use pcb_core::package::{HoleSpec, PadSpec};
use pcb_core::shape::Shape;
use sch_core::{PinKind, PinSide};
use serde_json::Value;
use std::collections::BTreeMap;

/// One unit of the file in mm.
const UNIT: f64 = 0.254;

/// The name this source is called by, in the part's category and description.
pub const SOURCE: &str = "EasyEDA";

/// A document, or a part placed in one: its fields, its origin and its shapes.
struct Doc {
    title: String,
    para: BTreeMap<String, String>,
    origin: (f64, f64),
    shapes: Vec<String>,
}

fn num(s: Option<&&str>) -> Option<f64> {
    s.and_then(|s| s.trim().trim_end_matches("pt").parse::<f64>().ok()).filter(|v| v.is_finite())
}

fn round(v: f64) -> f64 {
    (v * 10000.0).round() / 10000.0
}

/// The numbers of a list of points ("10 20 30 40", commas allowed), in pairs.
fn pairs(s: &str) -> Vec<(f64, f64)> {
    let v: Vec<f64> = s.split(|c: char| c.is_whitespace() || c == ',').filter_map(|w| w.parse().ok()).collect();
    v.chunks_exact(2).map(|c| (c[0], c[1])).collect()
}

/// "package`CK17-B`name`X`" as fields.
fn ticks(s: &str) -> BTreeMap<String, String> {
    let w: Vec<&str> = s.split('`').collect();
    w.chunks_exact(2).map(|c| (c[0].to_string(), c[1].to_string())).collect()
}

impl Doc {
    fn field(&self, keys: &[&str]) -> String {
        keys.iter().find_map(|k| self.para.get(*k).map(|v| v.trim()).filter(|v| !v.is_empty())).unwrap_or("").to_string()
    }

    /// A point of the file in mm from the origin, y up.
    fn mm(&self, x: f64, y: f64) -> [f64; 2] {
        [round((x - self.origin.0) * UNIT), round(-(y - self.origin.1) * UNIT)]
    }

    fn has(&self, head: &str) -> bool {
        self.shapes.iter().any(|s| s.split('~').next() == Some(head))
    }

    /// From the JSON object holding `head` and `shape`.
    fn read(v: &Value, title: &str) -> Option<Doc> {
        let shapes: Vec<String> = v.get("shape")?.as_array()?.iter().filter_map(|s| s.as_str().map(String::from)).collect();
        let head = v.get("head")?;
        let mut d = Doc { title: title.to_string(), para: BTreeMap::new(), origin: (0.0, 0.0), shapes };
        match head {
            // the older form: "7~1.7.5~400~300~package`X`..."
            Value::String(s) => {
                let w: Vec<&str> = s.split('~').collect();
                d.origin = (num(w.get(2)).unwrap_or(0.0), num(w.get(3)).unwrap_or(0.0));
                d.para = w.iter().find(|p| p.contains('`')).map(|p| ticks(p)).unwrap_or_default();
            }
            _ => {
                let n = |k: &str| head.get(k).and_then(|x| x.as_f64().or_else(|| x.as_str()?.trim().parse().ok())).unwrap_or(0.0);
                d.origin = (n("x"), n("y"));
                if let Some(p) = head.get("c_para").and_then(Value::as_object) {
                    d.para = p.iter().filter_map(|(k, v)| Some((k.clone(), v.as_str().map(String::from).or_else(|| v.as_f64().map(|n| n.to_string()))?))).collect();
                }
            }
        }
        Some(d)
    }

    /// The parts placed in a schematic or a board, each as a document of its own.
    fn placed(&self) -> Vec<Doc> {
        self.shapes
            .iter()
            .filter(|s| s.starts_with("LIB~"))
            .filter_map(|s| {
                let mut it = s.split("#@$");
                let w: Vec<&str> = it.next()?.split('~').collect();
                let mut d = Doc { title: String::new(), para: ticks(w.get(3).copied().unwrap_or("")), origin: (num(w.get(1))?, num(w.get(2))?), shapes: it.map(String::from).collect() };
                if num(w.get(4)).is_some_and(|a| a.rem_euclid(360.0) != 0.0) {
                    d.para.insert("\u{1}turned".into(), "1".into());
                }
                Some(d)
            })
            .collect()
    }
}

/// Every document in the JSON, wherever it is (a project's file holds several; a document may be a string of JSON in `dataStr`).
fn documents(v: &Value, title: &str, depth: usize, out: &mut Vec<Doc>) {
    if depth > 12 {
        return;
    }
    match v {
        Value::Object(m) => {
            let title = m.get("title").and_then(Value::as_str).unwrap_or(title);
            if let Some(d) = Doc::read(v, title) {
                out.push(d);
                return;
            }
            for (k, x) in m {
                match x {
                    Value::String(s) if k == "dataStr" => {
                        if let Ok(x) = serde_json::from_str::<Value>(s) {
                            documents(&x, title, depth + 1, out);
                        }
                    }
                    _ => documents(x, title, depth + 1, out),
                }
            }
        }
        Value::Array(a) => a.iter().for_each(|x| documents(x, title, depth + 1, out)),
        _ => {}
    }
}

/// The lines of an SVG path (curves and arcs as short lines), in the file's units.
fn path(d: &str) -> Vec<Vec<(f64, f64)>> {
    // the words: a letter, or a number ("10-20", "1.5.5" and "1e-3" are written without spaces too)
    let mut words: Vec<String> = vec![];
    let mut prev = ' ';
    for c in d.chars() {
        let exponent = matches!(prev, 'e' | 'E');
        if c.is_ascii_digit() || (matches!(c, '-' | '+') && exponent) || (matches!(c, 'e' | 'E') && prev.is_ascii_digit()) {
            match words.last_mut() {
                Some(w) if prev.is_ascii_digit() || matches!(prev, '.' | '-' | '+') || exponent => w.push(c),
                _ => words.push(c.to_string()),
            }
        } else if c == '.' {
            match words.last_mut() {
                Some(w) if (prev.is_ascii_digit() || matches!(prev, '-' | '+')) && !w.contains('.') => w.push(c),
                _ => words.push(c.to_string()),
            }
        } else if c.is_ascii_alphabetic() || matches!(c, '-' | '+') {
            words.push(c.to_string());
        }
        prev = c;
    }
    let mut out: Vec<Vec<(f64, f64)>> = vec![];
    let (mut at, mut start, mut control, mut cmd, mut i) = ((0.0, 0.0), (0.0, 0.0), None::<(f64, f64)>, 'M', 0);
    while i < words.len() {
        if let Some(c) = words[i].chars().next().filter(|c| c.is_ascii_alphabetic()) {
            (cmd, i) = (c, i + 1);
            if matches!(c, 'Z' | 'z') {
                if let Some(l) = out.last_mut() {
                    l.push(start);
                }
                (at, control) = (start, None);
                continue;
            }
        }
        let n = match cmd.to_ascii_uppercase() {
            'M' | 'L' | 'T' => 2,
            'H' | 'V' => 1,
            'S' | 'Q' => 4,
            'C' => 6,
            'A' => 7,
            _ => break,
        };
        let Some(v) = words.get(i..i + n).and_then(|w| w.iter().map(|w| w.parse::<f64>().ok()).collect::<Option<Vec<_>>>()) else { break };
        i += n;
        let rel = if cmd.is_ascii_lowercase() { at } else { (0.0, 0.0) };
        let p = |k: usize| (v[k] + rel.0, v[k + 1] + rel.1);
        let mirrored = control.map_or(at, |c| (2.0 * at.0 - c.0, 2.0 * at.1 - c.1));
        if cmd.eq_ignore_ascii_case(&'M') {
            (at, start, control) = (p(0), p(0), None);
            out.push(vec![at]);
            cmd = if cmd == 'm' { 'l' } else { 'L' };
            continue;
        }
        if out.is_empty() {
            out.push(vec![at]);
        }
        let line = out.last_mut().expect("just made");
        let curve = |c1: (f64, f64), c2: (f64, f64), e: (f64, f64), line: &mut Vec<(f64, f64)>| {
            for k in 1..=12 {
                let t = k as f64 / 12.0;
                let u = 1.0 - t;
                let w = [u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t];
                line.push((w[0] * at.0 + w[1] * c1.0 + w[2] * c2.0 + w[3] * e.0, w[0] * at.1 + w[1] * c1.1 + w[2] * c2.1 + w[3] * e.1));
            }
        };
        // a curve with one control point as the one with two
        let raise = |q: (f64, f64), e: (f64, f64)| ((at.0 + 2.0 * (q.0 - at.0) / 3.0, at.1 + 2.0 * (q.1 - at.1) / 3.0), (e.0 + 2.0 * (q.0 - e.0) / 3.0, e.1 + 2.0 * (q.1 - e.1) / 3.0));
        let mut next = None;
        let end = match cmd.to_ascii_uppercase() {
            'H' => (v[0] + rel.0, at.1),
            'V' => (at.0, v[0] + rel.1),
            'C' => {
                curve(p(0), p(2), p(4), line);
                next = Some(p(2));
                p(4)
            }
            'S' => {
                curve(mirrored, p(0), p(2), line);
                next = Some(p(0));
                p(2)
            }
            'Q' | 'T' => {
                let (q, e) = if n == 4 { (p(0), p(2)) } else { (mirrored, p(0)) };
                let (a, b) = raise(q, e);
                curve(a, b, e, line);
                next = Some(q);
                e
            }
            'A' => {
                line.extend(arc(at, (v[0].abs(), v[1].abs()), v[2], v[3] != 0.0, v[4] != 0.0, p(5)));
                p(5)
            }
            _ => p(0),
        };
        if line.last() != Some(&end) {
            line.push(end);
        }
        (at, control) = (end, next);
    }
    out.retain(|l| l.len() > 1);
    out
}

/// The points along an SVG arc after its start, up to its end (the centre from the two ends, as the SVG standard has it).
fn arc(a: (f64, f64), r: (f64, f64), turn: f64, large: bool, sweep: bool, b: (f64, f64)) -> Vec<(f64, f64)> {
    if r.0 < 1e-9 || r.1 < 1e-9 || a == b {
        return vec![b];
    }
    let (s, c) = turn.to_radians().sin_cos();
    let (dx, dy) = ((a.0 - b.0) / 2.0, (a.1 - b.1) / 2.0);
    let (x, y) = (c * dx + s * dy, -s * dx + c * dy);
    let grow = ((x / r.0).powi(2) + (y / r.1).powi(2)).sqrt().max(1.0);
    let (rx, ry) = (r.0 * grow, r.1 * grow);
    let den = (rx * y).powi(2) + (ry * x).powi(2);
    let k = ((rx * ry).powi(2) - den).max(0.0) / den;
    let k = if large == sweep { -k.sqrt() } else { k.sqrt() };
    let (cx, cy) = (k * rx * y / ry, -k * ry * x / rx);
    let (mx, my) = (c * cx - s * cy + (a.0 + b.0) / 2.0, s * cx + c * cy + (a.1 + b.1) / 2.0);
    let t0 = ((y - cy) / ry).atan2((x - cx) / rx);
    let mut d = ((-y - cy) / ry).atan2((-x - cx) / rx) - t0;
    if sweep && d < 0.0 {
        d += std::f64::consts::TAU;
    } else if !sweep && d > 0.0 {
        d -= std::f64::consts::TAU;
    }
    let n = ((d.abs() / 0.26).ceil() as usize).max(2);
    let mut out: Vec<(f64, f64)> = (1..n)
        .map(|i| {
            let (st, ct) = (t0 + d * i as f64 / n as f64).sin_cos();
            (mx + rx * ct * c - ry * st * s, my + rx * ct * s + ry * st * c)
        })
        .collect();
    out.push(b);
    out
}

// ---------------------------------------------------------------- symbols

struct Pin {
    art: ArtPin,
    name: String,
    kind: Option<PinKind>,
    named: bool,
}

/// A pin: "P~show~type~number~x~y~turn~id" ^^ its end ^^ its line ^^ its name ^^ its number ^^ the circle of "not" ^^ the clock.
fn pin(d: &Doc, s: &str, raw: &mut Vec<Raw>) -> Option<Pin> {
    let seg: Vec<Vec<&str>> = s.split("^^").map(|p| p.split('~').collect()).collect();
    let end = match seg.get(1).map(|w| (num(w.first()), num(w.get(1)))) {
        Some((Some(x), Some(y))) => (x, y),
        _ => (num(seg[0].get(4))?, num(seg[0].get(5))?),
    };
    // the body is where the pin's line goes from its end
    let pts: Vec<(f64, f64)> = seg.get(2).and_then(|w| w.first()).map(|p| path(p).concat()).unwrap_or_default();
    let away = |p: &(f64, f64)| (p.0 - end.0).hypot(p.1 - end.1);
    let far = pts.iter().copied().max_by(|a, b| away(a).total_cmp(&away(b))).filter(|p| away(p) > 1e-6);
    let side = match far {
        Some((x, y)) if (x - end.0).abs() >= (y - end.1).abs() => if x > end.0 { PinSide::Left } else { PinSide::Right },
        Some((_, y)) => if y > end.1 { PinSide::Top } else { PinSide::Bottom },
        None => match (num(seg[0].get(6)).unwrap_or(0.0).rem_euclid(360.0) / 90.0).round() as i32 % 4 {
            0 => PinSide::Right,
            1 => PinSide::Top,
            2 => PinSide::Left,
            _ => PinSide::Bottom,
        },
    };
    let text = |k: usize| seg.get(k).and_then(|w| w.get(4)).map(|t| t.trim()).filter(|t| !t.is_empty());
    let number = text(4).or_else(|| seg[0].get(3).map(|t| t.trim()).filter(|t| !t.is_empty()))?.to_string();
    let shown = |k: usize| seg.get(k).and_then(|w| w.first()) == Some(&"1");
    if let (true, Some(w)) = (shown(5), seg.get(5))
        && let (Some(x), Some(y)) = (num(w.get(1)), num(w.get(2)))
    {
        raw.push(Raw::Circle(d.mm(x, y), 3.0 * UNIT));
    }
    if let (true, Some(p)) = (shown(6), seg.get(6).and_then(|w| w.get(1))) {
        lines(d, p, raw);
    }
    let [x, y] = d.mm(end.0, end.1);
    Some(Pin {
        name: text(3).unwrap_or(&number).to_string(),
        kind: match seg[0].get(2).copied() {
            Some("1") => Some(PinKind::Input),
            Some("2") => Some(PinKind::Output),
            Some("3") => Some(PinKind::Bidir),
            Some("4") => Some(PinKind::PowerIn),
            _ => None,
        },
        named: shown(3),
        art: ArtPin { number, side, x, y, len: round(far.as_ref().map_or(0.0, away) * UNIT) },
    })
}

fn lines(d: &Doc, p: &str, raw: &mut Vec<Raw>) {
    raw.extend(path(p).into_iter().map(|l| Raw::Poly(l.into_iter().map(|(x, y)| d.mm(x, y)).collect())));
}

fn symbol(d: &Doc) -> Option<KicadSymbol> {
    let mut raw = vec![];
    let mut pins: Vec<Pin> = vec![];
    let (mut prefix, mut name) = (d.field(&["pre", "spicePre"]), d.field(&["name", "spiceSymbolName"]));
    for s in &d.shapes {
        let w: Vec<&str> = s.split('~').collect();
        let n = |k: usize| num(w.get(k));
        match w[0] {
            "P" => {
                if let Some(p) = pin(d, s, &mut raw)
                    && !pins.iter().any(|q| q.art.number == p.art.number)
                {
                    pins.push(p);
                }
            }
            // R~x~y~rx~ry~w~h
            "R" => {
                if let (Some(x), Some(y), Some(a), Some(b)) = (n(1), n(2), n(5), n(6)) {
                    raw.push(Raw::Rect(d.mm(x, y), d.mm(x + a, y + b)));
                }
            }
            "PL" | "PG" => {
                let mut p: Vec<[f64; 2]> = pairs(w.get(1).unwrap_or(&"")).into_iter().map(|(x, y)| d.mm(x, y)).collect();
                if w[0] == "PG" && p.len() > 2 {
                    p.push(p[0]);
                }
                if p.len() > 1 {
                    raw.push(Raw::Poly(p));
                }
            }
            "PT" | "A" | "PI" => lines(d, w.get(1).unwrap_or(&""), &mut raw),
            "C" | "E" => {
                if let (Some(x), Some(y), Some(rx)) = (n(1), n(2), n(3)) {
                    let ry = if w[0] == "E" { n(4).unwrap_or(rx) } else { rx };
                    raw.push(if (rx - ry).abs() < 1e-6 {
                        Raw::Circle(d.mm(x, y), rx * UNIT)
                    } else {
                        let at = |k: i32| (k as f64 * std::f64::consts::TAU / 32.0).sin_cos();
                        Raw::Poly((0..=32).map(|k| d.mm(x + rx * at(k).1, y + ry * at(k).0)).collect())
                    });
                }
            }
            // T~kind~x~y~turn~colour~font~size~…~text (the 13th): N and P are the value and the part number, L free words
            "T" => {
                let text = w.get(12).map_or("", |t| t.trim());
                match w.get(1) {
                    Some(&"P") if prefix.is_empty() => prefix = text.to_string(),
                    Some(&"N") if name.is_empty() => name = text.to_string(),
                    Some(&"L") if !text.is_empty() => {
                        if let (Some(x), Some(y)) = (n(2), n(3)) {
                            raw.push(Raw::Text(d.mm(x, y), text.to_string(), round(n(7).unwrap_or(7.0) * UNIT * 0.8)));
                        }
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }
    if pins.is_empty() {
        return None;
    }
    let rank = |s: PinSide| match s {
        PinSide::Left => 0,
        PinSide::Right => 1,
        PinSide::Top => 2,
        PinSide::Bottom => 3,
    };
    pins.sort_by(|a, b| {
        rank(a.art.side).cmp(&rank(b.art.side)).then_with(|| match a.art.side {
            PinSide::Left | PinSide::Right => b.art.y.total_cmp(&a.art.y),
            _ => a.art.x.total_cmp(&b.art.x),
        })
    });
    let prefix: String = prefix.chars().take_while(char::is_ascii_alphabetic).collect();
    let maker = d.field(&["BOM_Manufacturer Part", "Manufacturer Part"]);
    let name = [name, maker.clone(), d.title.clone()].into_iter().find(|n| !n.is_empty()).unwrap_or_else(|| "EasyEDA".into());
    let supplier = d.field(&["BOM_Supplier", "Supplier"]);
    let lcsc = d.field(&["BOM_Supplier Part", "Supplier Part", "LCSC Part", "LCSC"]);
    let lcsc_number = lcsc.strip_prefix('C').is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()));
    Some(KicadSymbol {
        value: name.clone(),
        prefix: if prefix.is_empty() { "U".into() } else { prefix },
        description: [d.field(&["BOM_Manufacturer", "Manufacturer"]), maker].into_iter().filter(|s| !s.is_empty() && *s != name).collect::<Vec<_>>().join(" "),
        datasheet: Some(d.field(&["link", "Datasheet", "datasheet"])).filter(|l| l.starts_with("http")).unwrap_or_default(),
        footprint: d.field(&["package"]),
        name,
        pins: pins.iter().map(|p| PinDef { unit: 0, number: p.art.number.clone(), name: p.name.clone(), side: Some(p.art.side), sim_only: false, gap: 0, kind: p.kind }).collect(),
        units: 1,
        drawing: Some(Drawing { raw, hide_names: pins.iter().all(|p| !p.named), pins: pins.into_iter().map(|p| p.art).collect() }),
        source: SOURCE,
        lcsc: if lcsc_number && (supplier.is_empty() || supplier.eq_ignore_ascii_case("LCSC")) { lcsc } else { String::new() },
    })
}

/// The documents of a part of several units ("LM358.1" and "LM358.2") made one part, its pins with their units.
fn join_units(syms: Vec<KicadSymbol>) -> Vec<KicadSymbol> {
    let base = |n: &str| n.rsplit_once('.').and_then(|(b, k)| Some((b.to_string(), k.parse::<u8>().ok().filter(|k| *k > 0)?)));
    let mut out: Vec<KicadSymbol> = vec![];
    for s in syms.iter() {
        let Some((name, _)) = base(&s.name) else {
            out.push(s.clone());
            continue;
        };
        let mut all: Vec<(u8, &KicadSymbol)> = syms.iter().filter_map(|t| base(&t.name).filter(|b| b.0 == name).map(|b| (b.1, t))).collect();
        all.sort_by_key(|a| a.0);
        // really the units of one: .1, .2, … without a gap
        if all.len() < 2 || all.iter().enumerate().any(|(i, a)| a.0 as usize != i + 1) {
            out.push(s.clone());
            continue;
        }
        if all[0].1.name != s.name {
            continue;
        }
        let mut one = KicadSymbol { name: name.clone(), value: name, drawing: None, units: all.len(), pins: vec![], ..s.clone() };
        for (k, t) in all {
            for p in &t.pins {
                if !one.pins.iter().any(|q| q.number == p.number) {
                    one.pins.push(PinDef { unit: k - 1, ..p.clone() });
                }
            }
        }
        out.push(one);
    }
    out
}

// ---------------------------------------------------------------- footprints

/// An outline as a pad of its own shape; None when it is not a plain outline.
fn outline_pad(pin: &str, pts: &[[f64; 2]]) -> Option<PadSpec> {
    let pts: Vec<pcb_core::model::Point> = pts.iter().map(|p| pcb_core::model::Point::new(p[0], p[1])).collect();
    let (at, poly) = crate::kicad_pad::placed(&Shape::from_points(&pts))?;
    let (lo, hi) = Shape { verts: poly.clone() }.bounds()?;
    Some(PadSpec { pin: pin.into(), x: at.x, y: at.y, shape: "poly".into(), w: hi.x - lo.x, h: hi.y - lo.y, r: 0.0, drill: None, slot: 0.0, slot_v: false, poly })
}

fn footprint(d: &Doc) -> Option<KicadFootprint> {
    let name = [d.field(&["package"]), d.title.clone()].into_iter().find(|n| !n.is_empty()).unwrap_or_else(|| "EasyEDA".into());
    let mut fp = KicadFootprint { name, description: String::new(), pads: vec![], holes: vec![], body: None, warnings: vec![] };
    let layer = |w: &[&str]| w.get(6).copied().unwrap_or("1").to_string();
    let any_front = d.shapes.iter().map(|s| s.split('~').collect::<Vec<_>>()).any(|w| w[0] == "PAD" && layer(&w) != "2");
    let (mut odd_angle, mut odd_shape, mut back, mut vias, mut bare, mut copper) = (false, false, false, false, false, false);
    let (mut lo, mut hi) = ([f64::MAX; 2], [f64::MIN; 2]);
    for s in &d.shapes {
        let w: Vec<&str> = s.split('~').collect();
        let n = |k: usize| num(w.get(k));
        match w[0] {
            // PAD~shape~x~y~w~h~layer~net~number~hole radius~points~turn~id~hole length~hole points~plated
            "PAD" => {
                let (Some(x), Some(y), Some(pw), Some(ph)) = (n(2), n(3), n(4), n(5)) else { continue };
                let number = w.get(8).map_or("", |t| t.trim()).to_string();
                let at = d.mm(x, y);
                let pts: Vec<[f64; 2]> = pairs(w.get(10).unwrap_or(&"")).into_iter().map(|(x, y)| d.mm(x, y)).collect();
                let turn = n(11).unwrap_or(0.0).rem_euclid(180.0);
                let (quarter, slanted) = ((turn - 90.0).abs() < 1e-3, turn > 1e-3 && turn < 180.0 - 1e-3 && (turn - 90.0).abs() >= 1e-3);
                let (mut pw, mut ph) = (round(pw * UNIT), round(ph * UNIT));
                if quarter {
                    std::mem::swap(&mut pw, &mut ph);
                }
                let drill = n(9).filter(|r| *r > 0.0).map(|r| round(2.0 * r * UNIT));
                let (mut slot, mut slot_v) = (0.0, false);
                if let (Some(l), Some(dr)) = (n(13).map(|l| round(l * UNIT)), drill)
                    && l > dr + 1e-6
                {
                    let h = pairs(w.get(14).unwrap_or(&""));
                    slot = l;
                    slot_v = if h.len() == 2 { (h[0].1 - h[1].1).abs() > (h[0].0 - h[1].0).abs() } else { ph > pw };
                }
                let unplated = w.get(15) == Some(&"N") && drill.is_some();
                if let (true, Some(dr)) = (unplated, drill)
                    && (number.is_empty() || (pw <= dr + 1e-3 && ph <= dr.max(slot) + 1e-3))
                {
                    fp.holes.push(HoleSpec { x: at[0], y: at[1], drill: dr, slot, slot_v });
                    continue;
                }
                if number.is_empty() || pw <= 0.0 || ph <= 0.0 {
                    continue;
                }
                match layer(&w).as_str() {
                    "1" | "11" => {}
                    "2" if !any_front => {}
                    "2" => {
                        back = true;
                        continue;
                    }
                    _ => continue, // an opening of the mask or the paste
                }
                bare |= unplated;
                let round_ends = matches!(w[1], "OVAL" | "ELLIPSE");
                if drill.is_none() && (w[1] == "POLYGON" || (slanted && (pw - ph).abs() > 1e-6 || slanted && !round_ends)) {
                    // a slanted oval: its outline from the two ends of its middle line, which the file gives
                    let pts = match (round_ends, pts.as_slice()) {
                        (true, [a, b]) => {
                            let r = pw.min(ph) / 2.0;
                            let to = (b[1] - a[1]).atan2(b[0] - a[0]);
                            let cap = |c: &[f64; 2], from: f64| (0..=12).map(|k| (from + k as f64 * std::f64::consts::PI / 12.0).sin_cos()).map(|(s, co)| [c[0] + r * co, c[1] + r * s]).collect::<Vec<_>>();
                            [cap(b, to - std::f64::consts::FRAC_PI_2), cap(a, to + std::f64::consts::FRAC_PI_2)].concat()
                        }
                        _ => pts,
                    };
                    if let Some(p) = outline_pad(&number, &pts) {
                        fp.pads.push(p);
                        continue;
                    }
                }
                odd_angle |= slanted && !(round_ends && (pw - ph).abs() < 1e-6);
                odd_shape |= w[1] == "POLYGON";
                let shape = match round_ends {
                    true if (pw - ph).abs() < 1e-6 => "circle",
                    true => "oval",
                    false => "rect",
                };
                fp.pads.push(PadSpec { pin: number, x: at[0], y: at[1], shape: shape.into(), w: pw, h: ph, r: 0.0, drill, slot, slot_v, poly: vec![] });
            }
            // HOLE~x~y~radius: the format's page calls it the diameter, but the files have the radius (as PAD's and VIA's are)
            "HOLE" => {
                if let (Some(x), Some(y), Some(r)) = (n(1), n(2), n(3)) {
                    let at = d.mm(x, y);
                    fp.holes.push(HoleSpec { x: at[0], y: at[1], drill: round(2.0 * r * UNIT), slot: 0.0, slot_v: false });
                }
            }
            "VIA" => vias = true,
            // layer 99 is the body as the part's own outline; a region on the copper is a land without a number
            "SOLIDREGION" => match w.get(1) {
                Some(&"99") => {
                    let p = w.get(3).copied().unwrap_or("");
                    let pts = if p.contains(['M', 'm']) { path(p).concat() } else { pairs(p) };
                    for (x, y) in pts {
                        let q = d.mm(x, y);
                        for k in 0..2 {
                            lo[k] = f64::min(lo[k], q[k]);
                            hi[k] = f64::max(hi[k], q[k]);
                        }
                    }
                }
                Some(&("1" | "2")) => copper = true,
                _ => {}
            },
            "TRACK" if matches!(w.get(2), Some(&("1" | "2"))) => copper = true,
            _ => {}
        }
    }
    if fp.pads.is_empty() {
        return None;
    }
    if hi[0] > lo[0] && hi[1] > lo[1] {
        fp.body = Some((round((lo[0] + hi[0]) / 2.0), round((lo[1] + hi[1]) / 2.0), round(hi[0] - lo[0]), round(hi[1] - lo[1])));
    }
    for (on, text) in [
        (d.para.contains_key("\u{1}turned"), "基板の上で回してあった部品なので、その向きのまま取り込みました"),
        (odd_shape, "自由形状のパッドを四角に置き換えました。ランドの形をデータシートで確かめてください"),
        (odd_angle, "パッドの斜めの角度は無視しました。ランドの形をデータシートで確かめてください"),
        (back, "裏の面だけのパッドは取り込みませんでした"),
        (vias, "パッドの中のビアは取り込みませんでした。放熱のビアは基板で足してください"),
        (copper, "パッドではない銅 (線や面) は取り込みませんでした"),
        (bare, "メッキの無い穴のパッドを、メッキつきにしました"),
    ] {
        if on {
            fp.warnings.push(text.into());
        }
    }
    Some(fp)
}

/// Does the text look like an EasyEDA document (rather than another JSON)?
pub fn looks_like(text: &str) -> bool {
    text.trim_start().starts_with(['{', '[']) && text.contains("\"shape\"") && text.contains("\"head\"")
}

/// The symbols and the footprints of an EasyEDA (Standard) file: one part's, or those placed in a schematic or a board.
pub fn read(text: &str) -> Result<KicadPackage, String> {
    let text = text.trim_start_matches('\u{feff}').trim_start();
    if text.starts_with("[\"DOCTYPE\"") {
        return Err("EasyEDA Pro 版のファイルは読めません。Standard 版 (Std) で開いて「ファイル → EasyEDA ソース」から保存した JSON を選んでください".into());
    }
    let v: Value = serde_json::from_str(text).map_err(|e| format!("JSON として読めませんでした: {e}。EasyEDA の「ファイル → EasyEDA ソース」から保存したファイルを、そのまま選んでください"))?;
    let mut docs = vec![];
    documents(&v, "", 0, &mut docs);
    if docs.is_empty() {
        return Err("EasyEDA (Standard 版) のファイルではありません。head と shape が見つかりません".into());
    }
    let docs: Vec<Doc> = docs.into_iter().flat_map(|d| if d.has("LIB") { d.placed() } else { vec![d] }).collect();
    let mut pkg = KicadPackage::default();
    for d in &docs {
        if d.has("P")
            && let Some(s) = symbol(d)
            && !pkg.symbols.iter().any(|t| t.name == s.name && t.pins == s.pins)
        {
            pkg.symbols.push(s);
        }
        if d.has("PAD")
            && let Some(f) = footprint(d)
            && !pkg.footprints.iter().any(|g| g.name == f.name)
        {
            pkg.footprints.push(f);
        }
    }
    pkg.symbols = join_units(pkg.symbols);
    if pkg.symbols.is_empty() && pkg.footprints.is_empty() {
        return Err("取り込める部品 (ピンのある記号か、パッドのあるフットプリント) がありません".into());
    }
    Ok(pkg)
}

/// A footprint that came alone, with a symbol made from its pad numbers (`kicad::symbol_from_footprint`).
pub fn alone(fp: KicadFootprint) -> (KicadSymbol, KicadFootprint) {
    let (mut s, fp) = crate::kicad::symbol_from_footprint(fp);
    s.source = SOURCE;
    (s, fp)
}

/// The footprints of a file, for a symbol that came from another one.
pub fn read_footprint(text: &str) -> Result<KicadFootprint, String> {
    read(text)?.footprints.into_iter().next().ok_or_else(|| "このファイルにはフットプリントがありません。フットプリントを開いて保存した JSON を選んでください".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kicad::{pick_footprint, to_part};

    // made by hand after the format's description: an amplifier of five pins on a box, and its SOT-23-5
    const SYMBOL: &str = include_str!("../testdata/easyeda_symbol.json");
    const FOOTPRINT: &str = include_str!("../testdata/easyeda_footprint.json");

    #[test]
    fn a_symbol_and_its_footprint_become_a_part() {
        let s = read(SYMBOL).unwrap().symbols.remove(0);
        assert_eq!((s.name.as_str(), s.prefix.as_str(), s.footprint.as_str(), s.lcsc.as_str()), ("AMP-1", "U", "SOT-23-5_T", "C123456"));
        let fp = read(FOOTPRINT).unwrap().footprints;
        assert_eq!(pick_footprint(&s, &fp), Some(0));
        let d = to_part(&s, Some(&fp[0])).unwrap();
        assert!(d.validate().iter().all(|i| !i.error), "{:?}", d.validate());
        assert_eq!((d.category.as_str(), d.shops.get("lcsc").map(String::as_str)), ("EasyEDA", Some("C123456")));
        assert!(d.description.contains("EasyEDA から取り込み") && !d.description.contains("KiCad"), "{}", d.description);
        // the drawing came along: every pin where the file has it
        assert!(d.symbol_art.is_some(), "{}", d.description);
        let of = |n: &str| d.pins.iter().find(|p| p.number == n).unwrap();
        assert_eq!((of("3").name.as_str(), of("3").side, of("3").kind), ("IN+", Some(PinSide::Left), Some(PinKind::Input)));
        assert_eq!((of("1").name.as_str(), of("1").side), ("OUT", Some(PinSide::Right)));
        assert_eq!((of("5").side, of("2").side), (Some(PinSide::Top), Some(PinSide::Bottom)));
        // pin 1 at the lower left, 0.95 mm apart, y up; the pads stand upright (turned by 90 degrees in the file)
        let pad = |n: &str| fp[0].pads.iter().find(|p| p.pin == n).unwrap();
        assert!((pad("1").x + 0.95).abs() < 0.01 && pad("1").y < -1.0 && pad("5").y > 1.0, "{:?}", pad("1"));
        assert!((pad("1").w - 0.6).abs() < 0.01 && (pad("1").h - 1.1).abs() < 0.01, "{:?}", pad("1"));
        let b = fp[0].body.unwrap();
        assert!((b.2 - 2.9).abs() < 0.02 && (b.3 - 1.6).abs() < 0.02, "{b:?}");
    }

    fn pads(shapes: &[&str]) -> KicadFootprint {
        let v = serde_json::json!({"head": {"docType": "4", "x": 100, "y": 100, "c_para": {"package": "X"}}, "shape": shapes});
        read(&v.to_string()).unwrap().footprints.remove(0)
    }

    #[test]
    fn pads_of_every_shape() {
        let fp = pads(&[
            "PAD~OVAL~100~100~6~16~11~~1~1.8~100 95 100 105~0~a~11~100 103.7 100 96.3~Y",
            "PAD~ELLIPSE~120~100~8~8~1~~2~0~~0~b~0~~Y",
            "PAD~POLYGON~140~100~10~10~1~~3~0~135 95 145 95 140 105~0~c~0~~Y",
            "PAD~RECT~160~100~10~4~1~~4~0~155.05 97.88 157.88 95.05 164.95 102.12 162.12 104.95~315~d~0~~Y",
            "PAD~ELLIPSE~180~100~4~4~11~~~2~~0~e~0~~N",
            "HOLE~200~90~2~f~0",
        ]);
        let p = &fp.pads;
        assert_eq!(p.iter().map(|p| p.shape.as_str()).collect::<Vec<_>>(), ["oval", "circle", "poly", "poly"]);
        assert!((p[0].drill.unwrap() - 0.9144).abs() < 1e-3 && (p[0].slot - 2.794).abs() < 1e-3 && p[0].slot_v, "{:?}", p[0]);
        assert!((p[3].w - 2.515).abs() < 0.01, "{:?}", p[3]);
        assert_eq!(fp.holes.len(), 2);
        // y up in ours: the hole above the origin in the file is above
        assert!((fp.holes[1].y - 2.54).abs() < 1e-6 && (fp.holes[1].drill - 1.016).abs() < 1e-6, "{:?}", fp.holes[1]);
    }

    #[test]
    fn a_part_placed_in_a_schematic() {
        let lib = "LIB~220~140~package`C0603`nameAlias`Value(F)`spicePre`C`~~0~gge66#@$T~N~214~129~0~#000080~Arial~~~~~comment~1u~1~start~gge68#@$T~P~214~120~0~#000080~Arial~~~~~comment~C1~1~start~gge69#@$PL~218 148 218 132~#A00000~1~0~none~gge70#@$P~show~0~1~200~140~180~gge71^^200~140^^M 210 140 h -10~#800^^0~214~140~0~1~start~~^^0~206~136~0~1~end~~^^^^#@$P~show~0~2~240~140~0~gge74^^240~140^^M 230 140 h 10~#800^^0~226~140~0~2~end~~^^0~234~136~0~2~start~~^^^^";
        let v = serde_json::json!({"schematics": [{"title": "S", "dataStr": {"head": {"docType": "1"}, "shape": [lib, lib]}}]});
        let p = read(&v.to_string()).unwrap();
        assert_eq!(p.symbols.len(), 1);
        let s = &p.symbols[0];
        assert_eq!((s.prefix.as_str(), s.footprint.as_str(), s.pins.len()), ("C", "C0603", 2));
        assert_eq!((s.pins[0].side, s.pins[1].side), (Some(PinSide::Left), Some(PinSide::Right)));
    }

    #[test]
    fn the_units_of_a_part_are_one() {
        let unit = |name: &str, a: u32| {
            let p = |n: u32, y: i32| format!("P~show~0~{n}~0~{y}~180~g^^0~{y}^^M 0 {y} h 10~#800^^1~0~0~0~P{n}~start~~^^1~0~0~0~{n}~end~~^^0^^0");
            serde_json::json!({"head": {"docType": "2", "x": 0, "y": 0, "c_para": {"pre": "U?", "name": name}}, "shape": [p(a, 0), p(a + 1, 10), p(8, 20)]})
        };
        let p = read(&serde_json::json!({"a": [unit("DUO.1", 1), unit("DUO.2", 5)]}).to_string()).unwrap();
        assert_eq!((p.symbols.len(), p.symbols[0].name.as_str(), p.symbols[0].units), (1, "DUO", 2));
        assert_eq!(p.symbols[0].pins.iter().map(|q| (q.number.as_str(), q.unit)).collect::<Vec<_>>(), [("1", 0), ("2", 0), ("8", 0), ("5", 1), ("6", 1)]);
        // one alone keeps its name
        assert_eq!(read(&unit("LD1117-3.3", 1).to_string()).unwrap().symbols[0].name, "LD1117-3.3");
    }

    #[test]
    fn paths_and_arcs() {
        let p = path("M10 20 h-5.5.5V30z m1,1 l2-3");
        assert_eq!(p[0], [(10.0, 20.0), (4.5, 20.0), (5.0, 20.0), (5.0, 30.0), (10.0, 20.0)]);
        assert_eq!(p[1], [(11.0, 21.0), (13.0, 18.0)]);
        // half a circle: every point a radius from the middle, over the side the sweep says (up on the screen)
        let a = path("M 0 0 A 5 5 0 0 1 10 0").remove(0);
        assert!(a.iter().all(|p| ((p.0 - 5.0).hypot(p.1) - 5.0).abs() < 1e-9), "{a:?}");
        assert!(a.iter().any(|p| p.1 < -4.9) && a.last() == Some(&(10.0, 0.0)), "{a:?}");
    }

    #[test]
    fn what_is_not_one_is_said() {
        assert!(read("[\"DOCTYPE\",\"SYMBOL\",\"1.1\"]\n[\"HEAD\",{}]").unwrap_err().contains("Pro"));
        assert!(read("{\"a\":1}").unwrap_err().contains("head"));
        assert!(read("(kicad)").unwrap_err().contains("JSON"));
        assert!(read_footprint(SYMBOL).unwrap_err().contains("フットプリント"));
        assert!(looks_like(SYMBOL) && !looks_like("{\"a\":1}"));
    }
}
