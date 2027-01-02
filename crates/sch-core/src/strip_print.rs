//! A stripboard / perfboard layout drawn to print at its real size (B5): the parts' side (the parts, the wire links, the holes'
//! names) and the copper side seen from below, left and right swapped (the strips and where to cut them, or the bare wires of a
//! perfboard, and the holes to solder). SVG in millimetres: printed at 100 %, a hole of the drawing lies on a hole of the board.

use crate::stripboard::{hole_name, At, StripLayout};
use std::fmt::Write;

/// The hole pitch (mm).
const PITCH: f64 = 2.54;
/// Room around the board for the rows' letters, the strips' names and the columns' numbers (mm).
const LEFT: f64 = 22.0;
const RIGHT: f64 = 22.0;
const TOP: f64 = 18.0;
const BOTTOM: f64 = 16.0;

/// Which face of the board the drawing shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Face {
    /// From above: where the parts and the wire links go.
    Parts,
    /// From below, left and right swapped: the copper, the cuts, the holes to solder.
    Copper,
}

/// Where hole `at` is drawn (mm from the drawing's top left): on the copper side, column 1 is at the right.
pub fn hole_xy(l: &StripLayout, face: Face, at: At) -> (f64, f64) {
    let col = match face {
        Face::Parts => at.1 as f64,
        Face::Copper => (l.cols.saturating_sub(1) - at.1.min(l.cols.saturating_sub(1))) as f64,
    };
    (LEFT + col * PITCH, TOP + at.0 as f64 * PITCH)
}

/// The drawing's size (mm).
pub fn page_size(l: &StripLayout) -> (f64, f64) {
    (LEFT + RIGHT + (l.cols.max(1) - 1) as f64 * PITCH, TOP + BOTTOM + (l.rows.max(1) - 1) as f64 * PITCH)
}

/// A printable colour for a net's wire links (the supplies red, ground black).
fn net_colour(net: &str) -> &'static str {
    let u = net.to_ascii_uppercase();
    if matches!(u.as_str(), "GND" | "0" | "VSS" | "AGND" | "DGND") {
        return "#222222";
    }
    if u.starts_with("VCC") || u.starts_with("VDD") || u.starts_with('+') || u.starts_with("VIN") || (u.contains('V') && u.starts_with(|c: char| c.is_ascii_digit())) {
        return "#d02020";
    }
    const PALETTE: [&str; 5] = ["#2266cc", "#1e9046", "#d68000", "#8a3cbe", "#139a9e"];
    PALETTE[net.bytes().fold(0usize, |a, b| a.wrapping_mul(31).wrapping_add(b as usize)) % PALETTE.len()]
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// The bare wires of a perfboard: along each piece of strip, from its first used hole to its last, and those drawn by hand.
pub fn perf_wires(l: &StripLayout) -> Vec<(At, At)> {
    l.perf_spans().into_iter().chain(l.bare.iter().copied()).collect()
}

/// The Inkscape namespace, so that the drawing's groups open as layers there (other programs read them as plain groups).
pub const INKSCAPE_NS: &str = r#"xmlns:inkscape="http://www.inkscape.org/namespaces/inkscape""#;

/// Opens a layer: a top-level group that Inkscape shows as a layer named `label` (Illustrator and Affinity read the top-level
/// groups as layers too).
fn open_layer(s: &mut String, id: &str, label: &str) {
    let _ = writeln!(s, r#"<g id="layer-{id}" inkscape:groupmode="layer" inkscape:label="{}">"#, esc(label));
}

/// An XML id from a part's name (letters, digits, `_`, `-` and `.` kept, anything else `_`).
fn part_id(refdes: &str) -> String {
    let body: String = refdes.chars().map(|c| if c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.') { c } else { '_' }).collect();
    format!("part-{body}")
}

/// One part's row of the parts list: its name, its value, the holes of its leads and how it goes on.
#[derive(Clone, Debug, PartialEq)]
pub struct ListRow {
    pub refdes: String,
    pub value: String,
    pub holes: String,
    pub how: String,
}

/// The parts list of a layout: every part on the board (in the layout's order), then the parts off the board (supplies and sources)
/// with the hole each pin's wire goes to.
pub fn parts_list(s: &crate::Schematic, l: &StripLayout) -> Vec<ListRow> {
    let flat = s.flat();
    let value = |r: &str| flat.components.iter().find(|c| c.refdes == r).map(|c| c.value.clone()).unwrap_or_default();
    let mut rows: Vec<ListRow> = l
        .parts
        .iter()
        .map(|p| {
            let holes = if p.leads.len() <= 4 {
                p.leads.iter().map(|(pin, a)| format!("{pin}:{}", hole_name(*a))).collect::<Vec<_>>().join(" ")
            } else {
                let first = p.leads.iter().find(|(pin, _)| pin == "1").or(p.leads.first());
                format!("1 番ピン {} ({} ピン)", first.map(|(_, a)| hole_name(*a)).unwrap_or_default(), p.leads.len())
            };
            ListRow { refdes: p.refdes.clone(), value: value(&p.refdes), holes, how: p.mount.describe() }
        })
        .collect();
    for (r, pins) in &l.off {
        let holes = pins.iter().map(|(pin, net, a)| format!("{pin}({net}):{}", hole_name(*a))).collect::<Vec<_>>().join(" ");
        rows.push(ListRow { refdes: r.clone(), value: value(r), holes, how: "基板の外。線で穴につなぐ".into() });
    }
    rows
}

/// About how wide `t` is at font size `size` (mm): a wide (Japanese) character is about the size, a narrow one about 0.55 of it.
fn text_width(t: &str, size: f64) -> f64 {
    t.chars().map(|c| if c.is_ascii() { 0.55 * size } else { size }).sum()
}

/// Splits `t` into lines no wider than `width` at font size `size`.
fn wrap(t: &str, size: f64, width: f64) -> Vec<String> {
    let mut lines = vec![String::new()];
    for c in t.chars() {
        let last = lines.last_mut().expect("one line");
        if !last.is_empty() && text_width(last, size) + text_width(&c.to_string(), size) > width {
            lines.push(c.to_string());
        } else {
            last.push(c);
        }
    }
    lines
}

/// The drawing of one face as an SVG text; `perf` for a perfboard (bare wires instead of strips), `title` on top. Each kind of thing
/// is a layer of its own (the board, the copper, the parts, the wires …) and each part a group, so a drawing program can hide or
/// pick them one by one.
pub fn strip_svg(l: &StripLayout, face: Face, perf: bool, title: &str) -> String {
    draw(l, face, perf, title, &[])
}

/// The drawing to print, with the parts list (`parts_list`) under the board on the parts' side, in a layer of its own.
pub fn strip_print_svg(s: &crate::Schematic, l: &StripLayout, face: Face, perf: bool, title: &str) -> String {
    let rows = if face == Face::Parts { parts_list(s, l) } else { vec![] };
    draw(l, face, perf, title, &rows)
}

/// Font size and line height of the parts list (mm), and the narrowest page that holds it.
const LIST_SIZE: f64 = 2.2;
const LIST_ROW: f64 = 3.4;
const LIST_MIN_WIDTH: f64 = 140.0;

fn draw(l: &StripLayout, face: Face, perf: bool, title: &str, list: &[ListRow]) -> String {
    let (bw_page, bh_page) = page_size(l);
    // the parts list: a heading, then each part (its "how" on the lines below when it does not fit)
    let w = if list.is_empty() { bw_page } else { bw_page.max(LIST_MIN_WIDTH) };
    let (col_value, col_holes) = (16.0, 36.0);
    let mut list_lines: Vec<(String, String, String)> = vec![];
    for r in list {
        list_lines.push((r.refdes.clone(), r.value.clone(), r.holes.clone()));
        if !r.how.is_empty() {
            for t in wrap(&r.how, LIST_SIZE * 0.9, w - col_holes - 6.0) {
                list_lines.push((String::new(), String::new(), t));
            }
        }
    }
    let list_h = if list.is_empty() { 0.0 } else { 8.0 + list_lines.len() as f64 * LIST_ROW + 4.0 };
    let h = bh_page + list_h;
    let mut s = String::new();
    let _ = writeln!(s, r#"<svg xmlns="http://www.w3.org/2000/svg" {INKSCAPE_NS} width="{w:.2}mm" height="{h:.2}mm" viewBox="0 0 {w:.2} {h:.2}" font-family="sans-serif">"#);
    let xy = |a: At| hole_xy(l, face, a);
    // the board: the paper, the board's edge half a pitch out from the outer holes
    open_layer(&mut s, "board", "基板");
    let _ = writeln!(s, r#"<rect x="0" y="0" width="{w:.2}" height="{h:.2}" fill="white"/>"#);
    let (x0, y0) = xy((0, if face == Face::Parts { 0 } else { l.cols.saturating_sub(1) }));
    let bw = (l.cols.max(1) - 1) as f64 * PITCH + PITCH;
    let bh = (l.rows.max(1) - 1) as f64 * PITCH + PITCH;
    let _ = writeln!(s, r##"<rect x="{:.2}" y="{:.2}" width="{bw:.2}" height="{bh:.2}" fill="#fbf4e4" stroke="#888" stroke-width="0.2"/>"##, x0 - PITCH / 2.0, y0 - PITCH / 2.0);
    s.push_str("</g>\n");
    // the copper: the strips cut at the cuts, or the bare wires of a perfboard
    if face == Face::Copper {
        open_layer(&mut s, "copper", if perf { "銅 (すずめっき線)" } else { "銅 (帯)" });
        if perf {
            for (a, b) in perf_wires(l) {
                let ((ax, ay), (bx, by)) = (xy(a), xy(b));
                let _ = writeln!(s, r##"<line x1="{ax:.2}" y1="{ay:.2}" x2="{bx:.2}" y2="{by:.2}" stroke="#9aa0a8" stroke-width="0.7" stroke-linecap="round"/>"##);
            }
        } else {
            for (r, a, b) in l.pieces() {
                let ((ax, ay), (bx, _)) = (xy((r, a)), xy((r, b)));
                let (lo, hi) = (ax.min(bx), ax.max(bx));
                let _ = writeln!(s, r##"<rect x="{:.2}" y="{:.2}" width="{:.2}" height="1.7" rx="0.3" fill="#e2b48a"/>"##, lo - 1.1, ay - 0.85, hi - lo + 2.2);
            }
        }
        s.push_str("</g>\n");
    }
    // the holes
    open_layer(&mut s, "holes", "穴");
    for r in 0..l.rows {
        for c in (0..l.cols).filter(|c| !l.keepout.contains(&(r, *c))) {
            let (x, y) = xy((r, c));
            let _ = writeln!(s, r##"<circle cx="{x:.2}" cy="{y:.2}" r="0.45" fill="#777"/>"##);
        }
    }
    s.push_str("</g>\n");
    // the text: the title, the scale bar, the rows' letters and the strips' names (the parts' side: at the left; the copper side: at
    // the right, where the board's left edge now is), the columns' numbers every five
    open_layer(&mut s, "text", "文字と寸法");
    let face_name = match face {
        Face::Parts => "表 (部品の面)",
        Face::Copper => "裏 (銅の面・左右が逆)",
    };
    let _ = writeln!(s, r#"<text x="2" y="5" font-size="3.2">{} — {}</text>"#, esc(title), face_name);
    let _ = writeln!(s, r##"<text x="2" y="9" font-size="2.2" fill="#555">{} 列 × {} 行 (穴の間隔 2.54 mm)。100 % (実寸) で印刷すると、基板の右下の線が 10 mm になります</text>"##, l.cols, l.rows);
    let _ = writeln!(s, r#"<line x1="{:.2}" y1="{:.2}" x2="{:.2}" y2="{:.2}" stroke="black" stroke-width="0.4"/><text x="{:.2}" y="{:.2}" font-size="2.2" text-anchor="end">10 mm</text>"#, bw_page - 12.0, bh_page - 4.0, bw_page - 2.0, bh_page - 4.0, bw_page - 2.0, bh_page - 5.2);
    for r in 0..l.rows {
        let (x, y) = xy((r, 0));
        let letters = hole_name((r, 0)).trim_end_matches(|c: char| c.is_ascii_digit()).to_string();
        let (lx, anchor) = if face == Face::Parts { (x - 2.4, "end") } else { (x + 2.4, "start") };
        let name = l.homes.get(r as usize).filter(|n| !n.is_empty()).map(|n| format!(" {n}")).unwrap_or_default();
        let label = if face == Face::Parts { format!("{}{letters}", if name.is_empty() { String::new() } else { format!("{} ", name.trim()) }) } else { format!("{letters}{name}") };
        let _ = writeln!(s, r#"<text x="{lx:.2}" y="{:.2}" font-size="1.8" text-anchor="{anchor}">{}</text>"#, y + 0.6, esc(&label));
    }
    for c in (0..l.cols).filter(|c| c % 5 == 0 || *c + 1 == l.cols) {
        let (x, y) = xy((0, c));
        let _ = writeln!(s, r#"<text x="{x:.2}" y="{:.2}" font-size="1.8" text-anchor="middle">{}</text>"#, y - 2.4, c + 1);
    }
    s.push_str("</g>\n");
    // the sections: a frame and the name above it (both faces)
    if !l.sections.is_empty() {
        open_layer(&mut s, "sections", "区画");
        for (name, a, b) in &l.sections {
            let ((ax, ay), (bx, by)) = (xy(*a), xy(*b));
            let (lo, hi) = (ax.min(bx), ax.max(bx));
            let _ = writeln!(s, r##"<rect x="{:.2}" y="{:.2}" width="{:.2}" height="{:.2}" fill="none" stroke="#4455bb" stroke-width="0.35" stroke-dasharray="1.5 0.8"/>"##, lo - 1.4, ay - 1.4, hi - lo + 2.8, by - ay + 2.8);
            let _ = writeln!(s, r##"<text x="{:.2}" y="{:.2}" font-size="2" fill="#4455bb">{}</text>"##, lo - 1.2, ay - 1.8, esc(name));
        }
        s.push_str("</g>\n");
    }
    // the strips' names at each section's left end (the parts' side)
    if face == Face::Parts && !l.names.is_empty() {
        open_layer(&mut s, "nets", "ネットの名前");
        for (a, n) in &l.names {
            let (x, y) = xy(*a);
            let _ = writeln!(s, r#"<text x="{:.2}" y="{:.2}" font-size="1.3" fill="{}">{}</text>"#, x - 0.9, y - 0.7, net_colour(n), esc(n));
        }
        s.push_str("</g>\n");
    }
    let part_open = |s: &mut String, refdes: &str| {
        let _ = writeln!(s, r#"<g id="{}" inkscape:label="{}">"#, esc(&part_id(refdes)), esc(refdes));
    };
    match face {
        Face::Copper => {
            if !perf && !l.cuts.is_empty() {
                open_layer(&mut s, "cuts", "帯を切る所");
                for cut in &l.cuts {
                    let (x, y) = xy(*cut);
                    let d = 0.9;
                    let _ = writeln!(s, r##"<path d="M{:.2} {:.2}L{:.2} {:.2}M{:.2} {:.2}L{:.2} {:.2}" stroke="#d01010" stroke-width="0.45"/>"##, x - d, y - d, x + d, y + d, x - d, y + d, x + d, y - d);
                }
                s.push_str("</g>\n");
            }
            // the chips on this side: a body across their two pads, the name beside it
            open_layer(&mut s, "parts", "部品 (裏)");
            for p in l.parts.iter().filter(|p| matches!(p.mount, crate::mount::Mount::Back { .. })) {
                let [(_, a), (_, b)] = p.leads.as_slice() else { continue };
                let ((ax, ay), (bx, by)) = (xy(*a), xy(*b));
                let (x0, y0, w, h) = if (ay - by).abs() < 0.01 { (ax.min(bx) - 0.9, ay - 0.7, (ax - bx).abs() + 1.8, 1.4) } else { (ax - 0.7, ay.min(by) - 0.9, 1.4, (ay - by).abs() + 1.8) };
                part_open(&mut s, &p.refdes);
                let _ = writeln!(s, r##"<rect x="{x0:.2}" y="{y0:.2}" width="{w:.2}" height="{h:.2}" rx="0.2" fill="#555" stroke="#111" stroke-width="0.2"/>"##);
                let _ = writeln!(s, r#"<text x="{:.2}" y="{:.2}" font-size="1.3">{}</text>"#, x0 + w + 0.3, y0 + 1.0, esc(&p.refdes));
                s.push_str("</g>\n");
            }
            s.push_str("</g>\n");
            // the wires on this side (insulated: drawn in the net's colour, with a white middle to tell them from the copper)
            open_layer(&mut s, "wires", "裏の線");
            for k in l.links.iter().filter(|k| k.back) {
                let ((ax, ay), (bx, by)) = (xy(k.a), xy(k.b));
                let c = net_colour(&k.net);
                let _ = writeln!(s, r#"<g inkscape:label="{}"><line x1="{ax:.2}" y1="{ay:.2}" x2="{bx:.2}" y2="{by:.2}" stroke="{c}" stroke-width="0.6" stroke-linecap="round"/>"#, esc(&k.net));
                let _ = writeln!(s, r##"<line x1="{ax:.2}" y1="{ay:.2}" x2="{bx:.2}" y2="{by:.2}" stroke="#ffffff" stroke-width="0.15"/></g>"##);
            }
            s.push_str("</g>\n");
            // every hole with a lead or a wire's end in it: a ring to solder
            open_layer(&mut s, "solder", "はんだ付けする穴");
            let mut used: Vec<At> = l.used().into_iter().map(|(a, _)| a).collect();
            used.sort();
            used.dedup();
            for a in used {
                let (x, y) = xy(a);
                let _ = writeln!(s, r##"<circle cx="{x:.2}" cy="{y:.2}" r="0.85" fill="none" stroke="#333" stroke-width="0.3"/>"##);
            }
            s.push_str("</g>\n");
        }
        Face::Parts => {
            // (a chip on the copper side is drawn on that side's sheet)
            open_layer(&mut s, "parts", "部品");
            for p in l.parts.iter().filter(|p| !matches!(p.mount, crate::mount::Mount::Back { .. })) {
                let pts: Vec<(f64, f64)> = p.leads.iter().map(|(_, a)| xy(*a)).collect();
                if pts.is_empty() {
                    continue;
                }
                part_open(&mut s, &p.refdes);
                let (lo_x, hi_x) = pts.iter().fold((f64::MAX, f64::MIN), |m, q| (m.0.min(q.0), m.1.max(q.0)));
                let (lo_y, hi_y) = pts.iter().fold((f64::MAX, f64::MIN), |m, q| (m.0.min(q.1), m.1.max(q.1)));
                if p.leads.len() > 2 {
                    // a chip: its outline (the adapter board's or the socket's), pin 1 marked, the name in the middle
                    let fill = match p.mount {
                        crate::mount::Mount::Adapter { .. } => "#d8eedd",
                        crate::mount::Mount::Module { .. } => "#d8e4f4",
                        _ => "#eeeeee",
                    };
                    let _ = writeln!(s, r##"<rect x="{:.2}" y="{:.2}" width="{:.2}" height="{:.2}" rx="0.4" fill="{fill}" stroke="#222" stroke-width="0.3"/>"##, lo_x - 1.2, lo_y - 1.4, hi_x - lo_x + 2.4, hi_y - lo_y + 2.8);
                    if let Some((_, a)) = p.leads.iter().find(|(pin, _)| pin == "1").or(p.leads.first()) {
                        let (x, y) = xy(*a);
                        let _ = writeln!(s, r##"<circle cx="{:.2}" cy="{:.2}" r="0.45" fill="#222"/>"##, x, y - 1.0);
                    }
                    let _ = writeln!(s, r#"<text x="{:.2}" y="{:.2}" font-size="2.2" text-anchor="middle">{}</text>"#, (lo_x + hi_x) / 2.0, (lo_y + hi_y) / 2.0 + 0.8, esc(&p.refdes));
                } else if let [(ax, ay), (bx, by)] = pts.as_slice() {
                    // a two-lead part: the leads, the body between them, the name beside it
                    let _ = writeln!(s, r##"<line x1="{ax:.2}" y1="{ay:.2}" x2="{bx:.2}" y2="{by:.2}" stroke="#555" stroke-width="0.3"/>"##);
                    let (mx, my) = ((ax + bx) / 2.0, (ay + by) / 2.0);
                    let vertical = (by - ay).abs() >= (bx - ax).abs();
                    let len = ((bx - ax).hypot(by - ay) * 0.5).clamp(2.0, 7.0);
                    let (rw, rh) = if vertical { (1.6, len) } else { (len, 1.6) };
                    let _ = writeln!(s, r##"<rect x="{:.2}" y="{:.2}" width="{rw:.2}" height="{rh:.2}" rx="0.5" fill="#f3dfb5" stroke="#333" stroke-width="0.25"/>"##, mx - rw / 2.0, my - rh / 2.0);
                    let _ = writeln!(s, r#"<text x="{:.2}" y="{:.2}" font-size="1.7">{}</text>"#, mx + rw / 2.0 + 0.4, my + 0.6, esc(&p.refdes));
                }
                for (x, y) in &pts {
                    let _ = writeln!(s, r##"<circle cx="{x:.2}" cy="{y:.2}" r="0.6" fill="#333"/>"##);
                }
                s.push_str("</g>\n");
            }
            s.push_str("</g>\n");
            // the wires on this side: insulated ones in the net's colour, tinned ones bare (grey, thinner); each wire a group
            open_layer(&mut s, "wires", "表の線");
            for k in l.links.iter().filter(|k| !k.back) {
                let ((ax, ay), (bx, by)) = (xy(k.a), xy(k.b));
                let (c, w) = if k.tinned { ("#9aa0a8".to_string(), 0.4) } else { (net_colour(&k.net).to_string(), 0.55) };
                let _ = writeln!(s, r#"<g inkscape:label="{}"><line x1="{ax:.2}" y1="{ay:.2}" x2="{bx:.2}" y2="{by:.2}" stroke="{c}" stroke-width="{w}" stroke-linecap="round"/>"#, esc(&k.net));
                for (x, y) in [(ax, ay), (bx, by)] {
                    let _ = writeln!(s, r#"<circle cx="{x:.2}" cy="{y:.2}" r="0.55" fill="{c}"/>"#);
                }
                s.push_str("</g>\n");
            }
            s.push_str("</g>\n");
            // the supplies off the board: their pin's name at the hole
            if !l.off.is_empty() {
                open_layer(&mut s, "off", "基板の外へ");
                for (r, pins) in &l.off {
                    part_open(&mut s, r);
                    for (pin, net, a) in pins {
                        let (x, y) = xy(*a);
                        let _ = writeln!(s, r#"<circle cx="{x:.2}" cy="{y:.2}" r="0.6" fill="{}"/><text x="{:.2}" y="{:.2}" font-size="1.5" fill="{}">{} {}</text>"#, net_colour(net), x + 0.8, y - 0.8, net_colour(net), esc(r), esc(pin));
                    }
                    s.push_str("</g>\n");
                }
                s.push_str("</g>\n");
            }
        }
    }
    // the parts list under the board
    if !list.is_empty() {
        open_layer(&mut s, "list", "部品表");
        let mut y = bh_page + 4.0;
        let _ = writeln!(s, r#"<text x="4" y="{y:.2}" font-size="3">部品表 ({} 個)</text>"#, list.len());
        y += 4.0;
        let _ = writeln!(s, r##"<text x="4" y="{y:.2}" font-size="{LIST_SIZE}" fill="#555">部品</text><text x="{col_value:.2}" y="{y:.2}" font-size="{LIST_SIZE}" fill="#555">値</text><text x="{col_holes:.2}" y="{y:.2}" font-size="{LIST_SIZE}" fill="#555">足の穴・付け方</text>"##);
        let _ = writeln!(s, r##"<line x1="4" y1="{:.2}" x2="{:.2}" y2="{:.2}" stroke="#999" stroke-width="0.2"/>"##, y + 1.0, w - 4.0, y + 1.0);
        for (refdes, value, text) in &list_lines {
            y += LIST_ROW;
            if refdes.is_empty() {
                let _ = writeln!(s, r##"<text x="{:.2}" y="{y:.2}" font-size="{:.2}" fill="#555">{}</text>"##, col_holes + 2.0, LIST_SIZE * 0.9, esc(text));
            } else {
                let _ = writeln!(s, r#"<text x="4" y="{y:.2}" font-size="{LIST_SIZE}">{}</text><text x="{col_value:.2}" y="{y:.2}" font-size="{LIST_SIZE}">{}</text><text x="{col_holes:.2}" y="{y:.2}" font-size="{LIST_SIZE}">{}</text>"#, esc(refdes), esc(value), esc(text));
            }
        }
        s.push_str("</g>\n");
    }
    s.push_str("</svg>\n");
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The copper side is the parts' side swapped left and right, a pitch is 2.54 mm, and every cut is drawn there.
    #[test]
    fn the_copper_side_is_the_mirror_and_to_scale() {
        let s: crate::Schematic = serde_json::from_str(include_str!("../../../docs/examples/ne555_blinker.schjson")).unwrap();
        let l = crate::test_layouts::strip(&s);
        let (fx, fy) = hole_xy(&l, Face::Parts, (2, 0));
        let (bx, by) = hole_xy(&l, Face::Copper, (2, l.cols - 1));
        assert_eq!((fx, fy), (bx, by), "column 1 on the parts' side is where the last column is from below");
        let (x1, _) = hole_xy(&l, Face::Parts, (0, 1));
        assert!((x1 - fx - 2.54).abs() < 1e-9);
        let back = strip_svg(&l, Face::Copper, false, "ne555");
        assert!(back.starts_with("<svg") && back.contains("mm\" height="));
        assert_eq!(back.matches("<path d=\"M").count(), l.cuts.len(), "a cross for every cut");
        let front = strip_svg(&l, Face::Parts, false, "ne555");
        assert!(l.parts.iter().all(|p| front.contains(&format!(">{}<", p.refdes))), "every part named");
        assert_eq!(front.matches("<path d=\"M").count(), 0, "no cuts on the parts' side");
        // a perfboard's copper side: the bare wires, no cuts
        let perf = strip_svg(&l, Face::Copper, true, "ne555");
        assert_eq!(perf.matches("<path d=\"M").count(), 0);
        assert_eq!(perf.matches("stroke=\"#9aa0a8\"").count(), perf_wires(&l).len());
    }

    /// Every kind of thing is in a layer of its own, each part is one group in the parts' layer, the groups close, and the sheet to
    /// print lists every part with its value under the board.
    #[test]
    fn layers_part_groups_and_the_parts_list() {
        let s: crate::Schematic = serde_json::from_str(include_str!("../../../docs/examples/ne555_blinker.schjson")).unwrap();
        let l = crate::test_layouts::strip(&s);
        let layers = |svg: &str| -> Vec<String> { svg.split("inkscape:groupmode=\"layer\" inkscape:label=\"").skip(1).map(|t| t.split('"').next().unwrap_or("").to_string()).collect() };
        let front = strip_print_svg(&s, &l, Face::Parts, false, "ne555");
        let back = strip_print_svg(&s, &l, Face::Copper, false, "ne555");
        assert!(front.contains(INKSCAPE_NS) && back.contains(INKSCAPE_NS));
        assert_eq!(layers(&front), ["基板", "穴", "文字と寸法", "ネットの名前", "部品", "表の線", "基板の外へ", "部品表"], "{front}");
        assert_eq!(layers(&back), ["基板", "銅 (帯)", "穴", "文字と寸法", "帯を切る所", "部品 (裏)", "裏の線", "はんだ付けする穴"]);
        for svg in [&front, &back] {
            assert_eq!(svg.matches("<g ").count(), svg.matches("</g>").count(), "every group closes");
        }
        for p in &l.parts {
            assert_eq!(front.matches(&format!("id=\"{}\"", part_id(&p.refdes))).count(), 1, "{} is one group", p.refdes);
        }
        // the parts list: a row per part on the board and per part off it, with the schematic's value
        let rows = parts_list(&s, &l);
        assert_eq!(rows.len(), l.parts.len() + l.off.len());
        let flat = s.flat();
        for r in &rows {
            let c = flat.components.iter().find(|c| c.refdes == r.refdes).expect("a part of the schematic");
            assert_eq!(r.value, c.value);
            assert!(front.contains(&format!(">{}</text><text", esc(&r.refdes))), "{} listed", r.refdes);
        }
        assert!(!back.contains("部品表"), "the list is on the parts' side only");
        // the drawing for the build sheet has no list, and the page is as wide as the board
        let plain = strip_svg(&l, Face::Parts, false, "ne555");
        assert!(!plain.contains("部品表") && plain.contains(&format!("width=\"{:.2}mm\"", page_size(&l).0)));
        // a long "how" wraps within the page
        assert!(wrap(&"あ".repeat(100), 2.0, 50.0).iter().all(|t| text_width(t, 2.0) <= 50.0 + 1e-9));
    }
}
