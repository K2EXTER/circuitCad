//! Graphs drawn as SVG: the charts of a maker's product page (Murata's impedance curves are an SVG the page's script draws,
//! saved from the browser) read like a PDF's vector graph. The texts become [`Word`]s (the tick labels for
//! [`crate::graph::number_labels`] and [`crate::axes`]), the stroked lines [`SvgLine`]s with their colour, and
//! [`SvgPage::strokes`] gives them to [`crate::graph::vector_curves`]. Only what charts use is read: `g`, `text` (with its
//! `tspan`s), `path`, `polyline`, `polygon` and `line`, their `transform`s (`translate`, `scale`, `matrix`, `rotate`) and
//! the stroke given as an attribute or in `style`. Positions are the SVG's own units from its top left.

use crate::text::{Rect, Stroke, Word};

/// A line the SVG strokes: its points (curves cut into short pieces), its stroke colour as written ("#7cb5ec",
/// "rgb(0,0,255)"), and whether it is dashed.
#[derive(Clone, Debug, PartialEq)]
pub struct SvgLine {
    pub points: Vec<(f32, f32)>,
    pub colour: String,
    pub dashed: bool,
}

/// What an SVG chart draws.
#[derive(Clone, Debug, Default)]
pub struct SvgPage {
    pub words: Vec<Word>,
    pub lines: Vec<SvgLine>,
}

impl SvgPage {
    /// The lines as strokes for [`crate::graph::vector_curves`].
    pub fn strokes(&self) -> Vec<Stroke> {
        self.lines.iter().map(|l| Stroke { points: l.points.clone(), width: 1.0, dashed: l.dashed }).collect()
    }

    /// The colour each curve of [`crate::graph::vector_curves`] was stroked in: the line that has the most of its points
    /// (a curve may start on the grid's corner).
    pub fn colour_of(&self, curve: &crate::graph::VectorCurve) -> Option<&str> {
        let has = |l: &SvgLine| curve.points.iter().filter(|p| l.points.iter().any(|q| (q.0 - p.0).abs() < 0.01 && (q.1 - p.1).abs() < 0.01)).count();
        self.lines.iter().map(|l| (has(l), l)).filter(|(n, _)| *n > 0).max_by_key(|(n, _)| *n).map(|(_, l)| l.colour.as_str())
    }

    /// The box around everything drawn.
    pub fn extent(&self) -> Rect {
        let pts = self.lines.iter().flat_map(|l| l.points.iter().copied()).chain(self.words.iter().flat_map(|w| [(w.rect.x0, w.rect.y0), (w.rect.x1, w.rect.y1)]));
        let (mut r, mut any) = (Rect { x0: f32::MAX, y0: f32::MAX, x1: f32::MIN, y1: f32::MIN }, false);
        for (x, y) in pts {
            any = true;
            r = Rect { x0: r.x0.min(x), y0: r.y0.min(y), x1: r.x1.max(x), y1: r.y1.max(y) };
        }
        if any { r } else { Rect { x0: 0.0, y0: 0.0, x1: 0.0, y1: 0.0 } }
    }
}

/// An affine transform [a b c d e f]: (x, y) → (a x + c y + e, b x + d y + f).
type Affine = [f64; 6];

const IDENTITY: Affine = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];

fn mul(m: Affine, n: Affine) -> Affine {
    [m[0] * n[0] + m[2] * n[1], m[1] * n[0] + m[3] * n[1], m[0] * n[2] + m[2] * n[3], m[1] * n[2] + m[3] * n[3], m[0] * n[4] + m[2] * n[5] + m[4], m[1] * n[4] + m[3] * n[5] + m[5]]
}

fn apply(m: Affine, p: (f64, f64)) -> (f32, f32) {
    ((m[0] * p.0 + m[2] * p.1 + m[4]) as f32, (m[1] * p.0 + m[3] * p.1 + m[5]) as f32)
}

/// The numbers in a list ("10,20 30", "-5e-1-2": a sign starts a new number).
fn numbers(s: &str) -> Vec<f64> {
    let mut out = vec![];
    let mut cur = String::new();
    let flush = |cur: &mut String, out: &mut Vec<f64>| {
        if let Ok(v) = cur.parse() {
            out.push(v);
        }
        cur.clear();
    };
    for c in s.chars() {
        let starts_new = (c == '-' || c == '+') && !cur.is_empty() && !cur.ends_with(['e', 'E']);
        let dot_again = c == '.' && cur.contains('.') && !cur.contains(['e', 'E']);
        if c.is_ascii_digit() || c == '.' || c == '-' || c == '+' || c == 'e' || c == 'E' {
            if starts_new || dot_again {
                flush(&mut cur, &mut out);
            }
            cur.push(c);
        } else {
            flush(&mut cur, &mut out);
        }
    }
    flush(&mut cur, &mut out);
    out
}

/// A `transform` attribute.
fn transform(s: &str) -> Affine {
    let mut m = IDENTITY;
    for part in s.split(')') {
        let Some((name, args)) = part.split_once('(') else { continue };
        let v = numbers(args);
        let get = |i: usize, d: f64| v.get(i).copied().unwrap_or(d);
        let t = match name.trim().trim_start_matches(',').trim() {
            "translate" => [1.0, 0.0, 0.0, 1.0, get(0, 0.0), get(1, 0.0)],
            "scale" => [get(0, 1.0), 0.0, 0.0, get(1, get(0, 1.0)), 0.0, 0.0],
            "matrix" if v.len() == 6 => [v[0], v[1], v[2], v[3], v[4], v[5]],
            "rotate" => {
                let (s, c) = get(0, 0.0).to_radians().sin_cos();
                let r = [c, s, -s, c, 0.0, 0.0];
                let (cx, cy) = (get(1, 0.0), get(2, 0.0));
                mul(mul([1.0, 0.0, 0.0, 1.0, cx, cy], r), [1.0, 0.0, 0.0, 1.0, -cx, -cy])
            }
            _ => IDENTITY,
        };
        m = mul(m, t);
    }
    m
}

/// The subpaths of a path's `d`, in the path's own units (curves cut into 8 pieces, arcs by their ends).
fn path_points(d: &str) -> Vec<Vec<(f64, f64)>> {
    // the commands and their numbers
    let mut cmds: Vec<(char, Vec<f64>)> = vec![];
    let mut start = None;
    for (i, c) in d.char_indices() {
        if c.is_ascii_alphabetic() && c != 'e' && c != 'E' {
            if let Some((k, s)) = start {
                cmds.push((k, numbers(&d[s..i])));
            }
            start = Some((c, i + 1));
        }
    }
    if let Some((k, s)) = start {
        cmds.push((k, numbers(&d[s..])));
    }
    let mut out: Vec<Vec<(f64, f64)>> = vec![];
    let (mut cur, mut first, mut ctrl) = ((0.0, 0.0), (0.0, 0.0), None::<(f64, f64)>);
    let cubic = |out: &mut Vec<Vec<(f64, f64)>>, p0: (f64, f64), p1: (f64, f64), p2: (f64, f64), p3: (f64, f64)| {
        for k in 1..=8 {
            let t = k as f64 / 8.0;
            let u = 1.0 - t;
            let at = |a: f64, b: f64, c: f64, d: f64| u * u * u * a + 3.0 * u * u * t * b + 3.0 * u * t * t * c + t * t * t * d;
            if let Some(o) = out.last_mut() {
                o.push((at(p0.0, p1.0, p2.0, p3.0), at(p0.1, p1.1, p2.1, p3.1)));
            }
        }
    };
    for (k, v) in cmds {
        let rel = k.is_ascii_lowercase();
        let off = |p: (f64, f64), cur: (f64, f64)| if rel { (cur.0 + p.0, cur.1 + p.1) } else { p };
        match k.to_ascii_uppercase() {
            'M' => {
                for (i, c) in v.chunks_exact(2).enumerate() {
                    cur = off((c[0], c[1]), cur);
                    if i == 0 {
                        first = cur;
                        out.push(vec![cur]);
                    } else if let Some(o) = out.last_mut() {
                        o.push(cur);
                    }
                }
                ctrl = None;
            }
            'L' | 'T' => {
                for c in v.chunks_exact(2) {
                    cur = off((c[0], c[1]), cur);
                    if let Some(o) = out.last_mut() {
                        o.push(cur);
                    }
                }
                ctrl = None;
            }
            'H' | 'V' => {
                for &n in &v {
                    cur = match (k.to_ascii_uppercase(), rel) {
                        ('H', true) => (cur.0 + n, cur.1),
                        ('H', false) => (n, cur.1),
                        (_, true) => (cur.0, cur.1 + n),
                        _ => (cur.0, n),
                    };
                    if let Some(o) = out.last_mut() {
                        o.push(cur);
                    }
                }
                ctrl = None;
            }
            'C' => {
                for c in v.chunks_exact(6) {
                    let (p1, p2, p3) = (off((c[0], c[1]), cur), off((c[2], c[3]), cur), off((c[4], c[5]), cur));
                    cubic(&mut out, cur, p1, p2, p3);
                    (cur, ctrl) = (p3, Some(p2));
                }
            }
            'S' => {
                for c in v.chunks_exact(4) {
                    let p1 = ctrl.map_or(cur, |q| (2.0 * cur.0 - q.0, 2.0 * cur.1 - q.1));
                    let (p2, p3) = (off((c[0], c[1]), cur), off((c[2], c[3]), cur));
                    cubic(&mut out, cur, p1, p2, p3);
                    (cur, ctrl) = (p3, Some(p2));
                }
            }
            'Q' => {
                for c in v.chunks_exact(4) {
                    let (q, p) = (off((c[0], c[1]), cur), off((c[2], c[3]), cur));
                    let p1 = (cur.0 + 2.0 / 3.0 * (q.0 - cur.0), cur.1 + 2.0 / 3.0 * (q.1 - cur.1));
                    let p2 = (p.0 + 2.0 / 3.0 * (q.0 - p.0), p.1 + 2.0 / 3.0 * (q.1 - p.1));
                    cubic(&mut out, cur, p1, p2, p);
                    cur = p;
                }
                ctrl = None;
            }
            'A' => {
                for c in v.chunks_exact(7) {
                    cur = off((c[5], c[6]), cur);
                    if let Some(o) = out.last_mut() {
                        o.push(cur);
                    }
                }
                ctrl = None;
            }
            'Z' => {
                if let Some(o) = out.last_mut() {
                    o.push(first);
                }
                cur = first;
                ctrl = None;
            }
            _ => {}
        }
    }
    out
}

/// `&amp;` and the like in text.
fn unescape(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        let tail = &rest[i..];
        let Some(end) = tail.find(';').filter(|e| *e <= 10) else {
            out.push('&');
            rest = &tail[1..];
            continue;
        };
        let name = &tail[1..end];
        let c = match name {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            "nbsp" => Some(' '),
            _ => name.strip_prefix("#x").and_then(|h| u32::from_str_radix(h, 16).ok()).or_else(|| name.strip_prefix('#').and_then(|d| d.parse().ok())).and_then(char::from_u32),
        };
        match c {
            Some(c) => out.push(c),
            None => out.push_str(&tail[..=end]),
        }
        rest = &tail[end + 1..];
    }
    out.push_str(rest);
    out
}

/// A tag's name and its attributes.
fn attributes(tag: &str) -> (String, Vec<(String, String)>) {
    let name: String = tag.chars().take_while(|c| !c.is_whitespace() && *c != '/').collect();
    let mut attrs = vec![];
    let mut rest = &tag[name.len()..];
    while let Some(eq) = rest.find('=') {
        let key = rest[..eq].trim().to_string();
        let after = rest[eq + 1..].trim_start();
        let Some(q) = after.chars().next().filter(|c| *c == '"' || *c == '\'') else { break };
        let Some(close) = after[1..].find(q) else { break };
        attrs.push((key, unescape(&after[1..1 + close])));
        rest = &after[close + 2..];
    }
    (name, attrs)
}

/// A presentation property: the attribute, or the same name in `style` ("stroke:#7cb5ec; stroke-width:2").
fn property<'a>(attrs: &'a [(String, String)], name: &str) -> Option<&'a str> {
    if let Some(v) = attrs.iter().find(|a| a.0 == name).map(|a| a.1.as_str()) {
        return Some(v.trim());
    }
    let style = attrs.iter().find(|a| a.0 == "style")?.1.as_str();
    style.split(';').filter_map(|d| d.split_once(':')).find(|(k, _)| k.trim() == name).map(|(_, v)| v.trim())
}

/// The text being read: where it starts (the SVG's units, after the transform), its size and anchor, and the letters.
struct OpenText {
    at: (f32, f32),
    size: f32,
    anchor: String,
    text: String,
    /// The text is set across (not turned: an axis's title written upward)
    level: bool,
}

/// Reads an SVG chart (its text, as saved from a browser or a file). Errors in Japanese when it is no SVG.
pub fn read(svg: &str) -> Result<SvgPage, String> {
    if !svg.contains("<svg") {
        return Err("SVG の図ではありません (<svg がありません)。ブラウザで図の SVG を保存したファイルを使ってください".into());
    }
    let mut page = SvgPage::default();
    // the transform of each open element, and whether it is a text
    let mut stack: Vec<(String, Affine)> = vec![];
    let mut text: Option<OpenText> = None;
    let mut size = 12.0f32;
    let mut rest = svg;
    let finish = |t: OpenText, page: &mut SvgPage| {
        let s = t.text.split_whitespace().collect::<Vec<_>>().join(" ");
        if s.is_empty() || !t.level {
            return;
        }
        let w = 0.55 * t.size * s.chars().count() as f32;
        let x0 = match t.anchor.as_str() {
            "middle" => t.at.0 - w / 2.0,
            "end" => t.at.0 - w,
            _ => t.at.0,
        };
        let rect = Rect { x0, y0: t.at.1 - 0.8 * t.size, x1: x0 + w, y1: t.at.1 + 0.2 * t.size };
        // each piece between spaces a word (a label "10 MHz" is the number and its unit)
        let mut x = x0;
        for piece in s.split(' ') {
            let pw = 0.55 * t.size * piece.chars().count() as f32;
            page.words.push(Word::on_line(piece, Rect { x0: x, x1: x + pw, ..rect }, t.at.1));
            x += pw + 0.55 * t.size;
        }
    };
    while let Some(i) = rest.find('<') {
        if let Some(t) = text.as_mut() {
            t.text.push_str(&unescape(&rest[..i]));
        }
        rest = &rest[i..];
        if let Some(r) = rest.strip_prefix("<!--") {
            rest = r.find("-->").map_or("", |e| &r[e + 3..]);
            continue;
        }
        let Some(end) = rest.find('>') else { break };
        let tag = &rest[1..end];
        rest = &rest[end + 1..];
        if tag.starts_with('?') || tag.starts_with('!') {
            continue;
        }
        if let Some(name) = tag.strip_prefix('/') {
            let name = name.trim();
            if let Some(pos) = stack.iter().rposition(|s| s.0 == name) {
                stack.truncate(pos);
            }
            if name == "text"
                && let Some(t) = text.take()
            {
                finish(t, &mut page);
            }
            continue;
        }
        let closed = tag.ends_with('/');
        let (name, attrs) = attributes(tag.trim_end_matches('/'));
        let parent = stack.last().map_or(IDENTITY, |s| s.1);
        let m = attrs.iter().find(|a| a.0 == "transform").map_or(parent, |a| mul(parent, transform(&a.1)));
        if let Some(fs) = property(&attrs, "font-size").and_then(|v| numbers(v).first().copied()) {
            size = fs as f32;
        }
        let num = |k: &str| attrs.iter().find(|a| a.0 == k).and_then(|a| numbers(&a.1).first().copied());
        match name.as_str() {
            "text" => {
                let at = apply(m, (num("x").unwrap_or(0.0), num("y").unwrap_or(0.0)));
                let level = m[1].abs() < 1e-6 && m[2].abs() < 1e-6;
                let scale = (m[0] * m[0] + m[1] * m[1]).sqrt() as f32;
                let anchor = property(&attrs, "text-anchor").unwrap_or("start").to_string();
                text = Some(OpenText { at, size: size * scale, anchor, text: String::new(), level });
            }
            "tspan" => {
                // a tspan placed on its own line (x and y given) after text already read: a new text
                if let Some(t) = text.as_mut()
                    && let (Some(x), Some(y)) = (num("x"), num("y"))
                    && !t.text.trim().is_empty()
                {
                    let next = OpenText { at: apply(parent, (x, y)), size: t.size, anchor: t.anchor.clone(), text: String::new(), level: t.level };
                    let old = std::mem::replace(t, next);
                    finish(old, &mut page);
                }
            }
            "path" | "polyline" | "polygon" | "line" => {
                let stroke = property(&attrs, "stroke").unwrap_or("none");
                if stroke != "none" && stroke != "transparent" {
                    let dashed = property(&attrs, "stroke-dasharray").is_some_and(|d| d != "none" && numbers(d).iter().any(|v| *v > 0.0));
                    let subpaths = match name.as_str() {
                        "path" => path_points(attrs.iter().find(|a| a.0 == "d").map_or("", |a| a.1.as_str())),
                        "line" => vec![vec![(num("x1").unwrap_or(0.0), num("y1").unwrap_or(0.0)), (num("x2").unwrap_or(0.0), num("y2").unwrap_or(0.0))]],
                        _ => {
                            let v = numbers(attrs.iter().find(|a| a.0 == "points").map_or("", |a| a.1.as_str()));
                            let mut p: Vec<(f64, f64)> = v.chunks_exact(2).map(|c| (c[0], c[1])).collect();
                            if name == "polygon"
                                && let Some(&f) = p.first()
                            {
                                p.push(f);
                            }
                            vec![p]
                        }
                    };
                    for sp in subpaths.into_iter().filter(|s| s.len() >= 2) {
                        page.lines.push(SvgLine { points: sp.into_iter().map(|p| apply(m, p)).collect(), colour: stroke.to_string(), dashed });
                    }
                }
            }
            _ => {}
        }
        if !closed {
            stack.push((name, m));
        }
    }
    Ok(page)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A chart as a product page draws it: a group moved into place, tick labels centred under the grid, a curve as a
    /// path of relative commands, a dashed one as a polyline, a grey grid line, and a filled band with no stroke (not a line).
    const CHART: &str = r##"<?xml version="1.0"?>
<svg xmlns="http://www.w3.org/2000/svg" width="400" height="300">
  <!-- the plot -->
  <g transform="translate(50,20)">
    <path d="M 0 200 L 300 200" stroke="#cccccc" />
    <path d="M 0 200 l 100 -50 l 100 -100 h 100" fill="none" stroke="#7cb5ec" stroke-width="2"/>
    <polyline points="0,180 150,120 300,60" style="stroke: rgb(255, 0, 0); stroke-dasharray: 4,2; fill:none"/>
    <path d="M 0 0 L 300 0" fill="#eee" />
  </g>
  <g font-size="10">
    <text x="50" y="235" text-anchor="middle">0</text>
    <text x="350" y="235" text-anchor="middle">3<tspan> MHz</tspan></text>
    <text x="40" y="224" text-anchor="end">0</text>
    <text x="40" y="24" text-anchor="end">1&#x3a9;</text>
    <text transform="rotate(-90 10 120)" x="10" y="120">Impedance</text>
  </g>
</svg>"##;

    #[test]
    fn a_charts_lines_and_labels_come_out_in_place() {
        let p = read(CHART).unwrap();
        assert_eq!(p.lines.len(), 3, "{:?}", p.lines);
        let curve = &p.lines[1];
        assert_eq!(curve.colour, "#7cb5ec");
        assert_eq!(curve.points, vec![(50.0, 220.0), (150.0, 170.0), (250.0, 70.0), (350.0, 70.0)]);
        assert!(p.lines[2].dashed && p.lines[2].colour == "rgb(255, 0, 0)" && p.lines[2].points[1] == (200.0, 140.0));
        let texts: Vec<&str> = p.words.iter().map(|w| w.text.as_str()).collect();
        // the turned axis title is left out; "3 MHz" is the number and its unit
        assert_eq!(texts, vec!["0", "3", "MHz", "0", "1Ω"]);
        // "3 MHz" centred under x = 350 (5 letters of 5.5 wide), "0" ending at x = 40
        assert!((p.words[1].rect.x0 - 336.25).abs() < 0.01, "{:?}", p.words[1].rect);
        assert!((p.words[3].rect.x1 - 40.0).abs() < 0.01);
        // the tick labels are found as numbers, the curves as vector curves with their colours
        let labels = crate::graph::number_labels(&p.words);
        assert!(labels.iter().any(|l| l.0 == "3"), "{labels:?}");
        let curves = crate::graph::vector_curves(&p.strokes(), &[], Rect { x0: 45.0, y0: 15.0, x1: 355.0, y1: 225.0 });
        assert_eq!(curves.iter().filter_map(|c| p.colour_of(c)).collect::<Vec<_>>(), vec!["#7cb5ec", "rgb(255, 0, 0)"]);
    }

    #[test]
    fn curves_and_number_lists_in_every_spelling() {
        assert_eq!(numbers("10,20 30-4.5.5e-1"), vec![10.0, 20.0, 30.0, -4.5, 0.05]);
        // a cubic from (0, 0) to (10, 0): 8 pieces, ending on its end point
        let c = path_points("M0 0C0 10 10 10 10 0");
        assert_eq!(c[0].len(), 9);
        assert_eq!(c[0][8], (10.0, 0.0));
        assert!((c[0][4].1 - 7.5).abs() < 1e-9);
        let m = transform("translate(10, 5) scale(2)");
        assert_eq!(apply(m, (1.0, 1.0)), (12.0, 7.0));
        assert!(read("<html></html>").unwrap_err().contains("SVG"));
    }
}
