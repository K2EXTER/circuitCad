//! The parts of a hand-built board (the prototype tab's stripboard and perfboard) as they stand on it: each one's body for the 3D
//! view (`add_part`: a resistor lying or standing, an LED's dome, a chip in its socket or on its adapter, a module on its headers, else
//! the library's body), which of them run into each other (`hand_clashes`) and the room each takes for the automatic placement
//! (`hand_rooms`, `sch_core::rooms`).
//!
//! Heights are in mm with z = 0 at the copper side's face and `T` at the parts' side's, as in `pcb_core::model3d`.

use crate::PartDef;
use pcb_core::body_clash::{body_clashes, part_slabs, BodyClash};
use pcb_core::footprints::Footprint;
use pcb_core::mesh::Mesh3d;
use pcb_core::mesh_build::{add, cross, rounded, scale, sub, unit, V3};
use pcb_core::model::{Board, Pad, PadShape, Part, Point, Side};
use pcb_core::model3d::BOARD_THICKNESS as T;
use sch_core::mount::Mount;
use sch_core::rooms::{leans, Rooms, Slab, LEANS, STIFF};
use sch_core::stripboard::{At, StripLayout, StripPart};
use sch_core::value::parse_value;
use sch_core::{Component, Kind, Schematic};
use std::sync::Arc;

/// The holes' pitch (mm).
pub const PITCH: f64 = 2.54;
pub const SILVER: [u8; 3] = [200, 202, 208];
pub const SOLDER: [u8; 3] = [176, 180, 188];
const BLACK: [u8; 3] = [30, 30, 34];
/// A tinned wire's and a lead's radius.
pub const BARE_R: f64 = 0.3;
/// A turned-pin socket's height, and a female header's (a module's).
const SOCKET_H: f64 = 4.2;
const HEADER_H: f64 = pcb_core::model3d::SOCKET_HEIGHT;

/// A board with the parts put on it (`add_part`), and the room each takes over it.
pub struct HandParts {
    pub board: Board,
    pub blocks: Vec<Block>,
}

/// Where the holes are on the board (mm, y up).
pub struct Grid {
    pub left: f64,
    pub top: f64,
}

impl Grid {
    pub fn xy(&self, row: f64, col: f64) -> (f64, f64) {
        (self.left + col * PITCH, self.top - row * PITCH)
    }

    pub fn at(&self, a: At, z: f64) -> V3 {
        let (x, y) = self.xy(f64::from(a.0), f64::from(a.1));
        [x, y, z]
    }
}

/// The lead going to the cathode (a diode's or LED's K) or the minus (an electrolytic's −), else the second: (first, second).
pub fn ends<P: Copy>(leads: &[(String, P)]) -> Option<(P, P)> {
    let minus = |pin: &str| matches!(pin.to_ascii_uppercase().as_str(), "K" | "-" | "−" | "C");
    let (a, b) = (leads.first()?, leads.get(1)?);
    Some(if minus(&a.0) && !minus(&b.0) { (b.1, a.1) } else { (a.1, b.1) })
}

/// An LED's colour from its value or model (red, green, blue, yellow, orange, white; red when it does not say).
pub fn led_rgb(c: Option<&Component>) -> [u8; 3] {
    let text = c.map(|c| format!("{} {} {}", c.value, c.footprint, c.custom.as_ref().map_or("", |s| s.name.as_str()))).unwrap_or_default().to_lowercase();
    // Kingbright's part numbers hold the colour as a code: WP7113SGD, APT1608QBC-D
    let code = c.and_then(|c| c.custom.as_ref()).map(|s| s.name.as_str()).and_then(|n| n.strip_prefix("WP7113").or_else(|| n.strip_prefix("APT1608")).or_else(|| n.strip_prefix("APT2012")));
    let text = match code {
        Some(k) if ["SG", "CG", "ZG"].iter().any(|w| k.starts_with(w)) => "green".into(),
        Some(k) if k.starts_with("QB") => "blue".into(),
        Some(k) if k.starts_with("SY") => "yellow".into(),
        Some(k) if k.starts_with("SE") => "orange".into(),
        Some(k) if k.starts_with("QW") => "white".into(),
        _ => text,
    };
    let has = |words: &[&str]| words.iter().any(|w| text.contains(w));
    if has(&["green", "grn", "緑"]) {
        [60, 200, 80]
    } else if has(&["blue", "blu", "青"]) {
        [60, 110, 240]
    } else if has(&["yellow", "yel", "黄"]) {
        [245, 215, 40]
    } else if has(&["orange", "橙"]) {
        [250, 140, 30]
    } else if has(&["white", "wht", "白"]) {
        [235, 235, 225]
    } else {
        [225, 45, 45]
    }
}

/// An electrolytic capacitor (a polarised footprint, or 10 µF and up), not a ceramic one.
pub fn electrolytic(c: Option<&Component>) -> bool {
    let Some(c) = c else { return false };
    let fp = c.footprint.to_ascii_uppercase();
    fp.starts_with("CP") || fp.contains("ELEC") || fp.contains("POLAR") || parse_value(&c.value).is_some_and(|v| v >= 9.9e-6)
}

/// A resistor's colour bands for its value (two digits, the multiplier, gold for 5 %).
pub fn bands(value: &str) -> Option<[[u8; 3]; 4]> {
    const C: [[u8; 3]; 10] = [
        [20, 20, 20],
        [120, 70, 30],
        [210, 40, 40],
        [240, 130, 30],
        [240, 220, 40],
        [40, 160, 60],
        [40, 90, 210],
        [140, 60, 180],
        [130, 130, 130],
        [250, 250, 250],
    ];
    let v = parse_value(value).filter(|v| *v >= 1.0 && v.is_finite())?;
    let exp = v.log10().floor() as i32 - 1;
    let digits = (v / 10f64.powi(exp)).round() as i32;
    let (a, b) = ((digits / 10).clamp(0, 9) as usize, (digits % 10).clamp(0, 9) as usize);
    let m = exp.clamp(0, 9) as usize;
    Some([C[a], C[b], C[m], [200, 160, 60]])
}

/// The room a part takes over the board: its corners and its height above it (a wire on top goes over it).
pub struct Block {
    pub lo: (f64, f64),
    pub hi: (f64, f64),
    pub height: f64,
}

/// How a part with leads in two rows or one lies: the middle of its leads, the unit vector along its rows (from pin 1 on), the one
/// across (from pin 1's row to the other), and the leads' reach from the middle both ways.
struct Lie {
    mid: V3,
    along: V3,
    across: V3,
    half: (f64, f64),
}

fn lie(holes: &[V3]) -> Lie {
    let n = holes.len() as f64;
    let mid = scale(holes.iter().fold([0.0; 3], |a, b| add(a, *b)), 1.0 / n);
    let span = |k: usize| holes.iter().map(|h| h[k]).fold(f64::MIN, f64::max) - holes.iter().map(|h| h[k]).fold(f64::MAX, f64::min);
    let along = holes.get(1).and_then(|b| unit(sub(*b, holes[0]))).unwrap_or(if span(0) >= span(1) { [1.0, 0.0, 0.0] } else { [0.0, 1.0, 0.0] });
    let up = [0.0, 0.0, 1.0];
    let mut across = cross(up, along);
    let reach = |d: V3| holes.iter().map(|h| pcb_core::mesh_build::dot(sub(*h, mid), d).abs()).fold(0.0, f64::max);
    if pcb_core::mesh_build::dot(sub(holes[0], mid), across) > 0.0 {
        across = scale(across, -1.0);
    }
    Lie { mid, along, across, half: (reach(along), reach(across)) }
}

/// The parts alone on a board of their own.
fn parts_of(parts: &[StripPart], rows: u16, sch: &Schematic, library: &[PartDef]) -> (Board, Grid) {
    let grid = Grid { left: PITCH, top: f64::from(rows) * PITCH };
    let mut b = HandParts { board: Board::new("hand_built", 2.0 * PITCH, grid.top + PITCH), blocks: vec![] };
    for p in parts {
        for (pin, a) in &p.leads {
            let (x, y) = grid.xy(f64::from(a.0), f64::from(a.1));
            let mut pad = Pad::new(Point::new(x, y), PadShape::Circle { d: 1.9 }, Some(1.0), Side::Top);
            (pad.refdes, pad.pin) = (p.refdes.clone(), pin.clone());
            b.board.pads.push(pad);
        }
    }
    for p in parts {
        add_part(&mut b, p, sch, library, &grid, &|_, _| String::new());
    }
    (b.board, grid)
}

/// The parts of the layout that cannot both be where they are (`b` the one to move: the small one of the two).
pub fn hand_clashes(l: &StripLayout, sch: &Schematic, library: &[PartDef]) -> Vec<BodyClash> {
    let gives = |r: &str| l.parts.iter().find(|p| p.refdes == r).is_some_and(|p| leans(p.leads.len(), &p.mount));
    body_clashes(&parts_of(&l.parts, l.rows, sch, library).0, STIFF)
        .into_iter()
        .filter(|c| c.move_by > LEANS || !(gives(&c.a) || gives(&c.b)))
        .map(|c| if gives(&c.a) && !gives(&c.b) { BodyClash { a: c.b, b: c.a, way: (-c.way.0, -c.way.1), ..c } } else { c })
        .collect()
}

/// The room each part of the schematic takes over its holes, measured from the same shapes as the 3D view's, for the automatic
/// placement (`perfboard::perf_layout_in`, `stripboard::strip_layout_in`).
pub fn hand_rooms(sch: &Schematic, library: Arc<Vec<PartDef>>) -> Rooms {
    let sch = sch.clone();
    Rooms::new(move |p: &StripPart| {
        let Some(first) = p.leads.first().map(|x| x.1) else { return vec![] };
        let (board, grid) = parts_of(std::slice::from_ref(p), p.leads.iter().map(|x| x.1 .0).max().unwrap_or(0) + 1, &sch, &library);
        let (x, y) = grid.xy(f64::from(first.0), f64::from(first.1));
        part_slabs(&board).into_iter().flatten().map(|(z, pts)| Slab::new(z, pts.into_iter().map(|(a, b)| (a - x, y - b)))).collect()
    })
}

/// Adds a part's body to `b.board` (a mesh made here, or the board tab's shape for its footprint), and the room it takes to
/// `b.blocks`. `name`: what the 3D window shows under the part's name, from its way on and its footprint.
pub fn add_part(b: &mut HandParts, p: &StripPart, sch: &Schematic, library: &[PartDef], grid: &Grid, name: &dyn Fn(&Mount, &str) -> String) {
    let (board, blocks) = (&mut b.board, &mut b.blocks);
    if p.leads.is_empty() {
        return;
    }
    let comp = sch.part(&p.refdes);
    let holes: Vec<V3> = p.leads.iter().map(|(_, a)| grid.at(*a, T)).collect();
    let fp_name = comp.map(Component::footprint_name).unwrap_or_default();
    let def = comp.and_then(|c| c.custom.as_ref()).and_then(|k| crate::part_for(library, Some(&k.name), &fp_name));
    let fp = def.and_then(|d| d.footprint().ok()).or_else(|| pcb_core::footprints::get(&fp_name));
    let value = comp.map(|c| c.value.clone()).unwrap_or_default();
    let mut mesh = Mesh3d::default();
    let mut bottom = false;
    match &p.mount {
        Mount::Socket { .. } => {
            dip(&mut mesh, &lie(&holes), &holes);
        }
        Mount::Adapter { width, .. } => {
            adapter(&mut mesh, &lie(&holes), &holes, *width == 0, fp.as_ref());
        }
        Mount::Module { .. } => {
            module(&mut mesh, &lie(&holes), &holes);
        }
        Mount::Back { size } => {
            chip(&mut mesh, &holes, comp, size);
            bottom = true;
        }
        Mount::Direct | Mount::Leaded | Mount::Wired => {
            // a lead part's own size only when it is the part that goes on (a chip's leaded twin has the usual size)
            let own = fp.as_ref().filter(|_| p.mount == Mount::Direct);
            if holes.len() != 2 || !two_lead(&mut mesh, p, comp, grid, own) {
                as_footprint(board, blocks, p, &holes, &fp_name, value, fp, def.and_then(|d| d.model3d.clone()));
                return;
            }
        }
    }
    let mid = scale(add(holes[0], holes[holes.len() - 1]), 0.5);
    // the mesh from the part's own middle, on the face it is on (turned over about the y axis for the copper side: `part_meshes`
    // mirrors it back)
    for v in &mut mesh.vertices {
        *v = if bottom { [-(v[0] - mid[0] as f32), v[1] - mid[1] as f32, -v[2]] } else { [v[0] - mid[0] as f32, v[1] - mid[1] as f32, v[2] - T as f32] };
    }
    if let Some((lo, hi)) = mesh.bounds()
        && !bottom
    {
        blocks.push(Block { lo: (lo[0] + mid[0], lo[1] + mid[1]), hi: (hi[0] + mid[0], hi[1] + mid[1]), height: hi[2] });
    }
    // (a name of its own for each part's shape; it is also what the 3D window shows under the part's name)
    let name = format!("{} ({})", name(&p.mount, &fp_name), p.refdes);
    board.models3d.insert(name.clone(), mesh);
    board.parts.push(Part { refdes: p.refdes.clone(), value, footprint: name, pos: Point::new(mid[0], mid[1]), rot: 0, side: if bottom { Side::Bottom } else { Side::Top } });
}

/// A part straight in the board with the board tab's shape for its footprint: where the footprint's pads fall on its holes the body of
/// the library (its data sheet's size, its maker's shape), else one guessed from the holes.
#[allow(clippy::too_many_arguments)]
fn as_footprint(board: &mut Board, blocks: &mut Vec<Block>, p: &StripPart, holes: &[V3], fp_name: &str, value: String, fp: Option<Footprint>, model: Option<Mesh3d>) {
    let fitted = fp.as_ref().and_then(|f| fit(f, p, holes));
    let mid = scale(holes.iter().fold([0.0; 3], |a, b| add(a, *b)), 1.0 / holes.len() as f64);
    let (pos, rot) = fitted.unwrap_or((Point::new(mid[0], mid[1]), 0));
    let name = if fitted.is_some() { fp_name.to_string() } else { format!("{fp_name}#{}", p.refdes) };
    if let Some(mut f) = fp {
        if fitted.is_none() {
            (f.name, f.body) = (name.clone(), None);
        }
        board.add_footprint(f);
    }
    if let Some(m) = model.filter(|_| fitted.is_some()) {
        board.models3d.insert(name.clone(), m);
    }
    let part = Part { refdes: p.refdes.clone(), value, footprint: name, pos, rot, side: Side::Top };
    let height = pcb_core::model3d::part_height_on(board, &part);
    let span = |k: usize| (holes.iter().map(|h| h[k]).fold(f64::MAX, f64::min) - 1.5, holes.iter().map(|h| h[k]).fold(f64::MIN, f64::max) + 1.5);
    let (x, y) = (span(0), span(1));
    blocks.push(Block { lo: (x.0, y.0), hi: (x.1, y.1), height });
    board.parts.push(part);
}

/// How the footprint lies with its pads on the part's holes (its leads bent by 1.3 mm at most): the part's place and quarter turns.
fn fit(fp: &Footprint, p: &StripPart, holes: &[V3]) -> Option<(Point, u8)> {
    let pairs: Vec<(Point, V3)> = p.leads.iter().zip(holes).filter_map(|((pin, _), h)| Some((fp.pads.iter().find(|q| &q.pin == pin)?.pos, *h))).collect();
    if pairs.is_empty() || pairs.len() < p.leads.len() {
        return None;
    }
    let n = pairs.len() as f64;
    (0..4u8)
        .map(|rot| {
            let turned: Vec<(Point, V3)> = pairs.iter().map(|(q, h)| (pcb_core::parts::rotate(*q, rot), *h)).collect();
            let pos = Point::new(turned.iter().map(|(q, h)| h[0] - q.x).sum::<f64>() / n, turned.iter().map(|(q, h)| h[1] - q.y).sum::<f64>() / n);
            let off = turned.iter().map(|(q, h)| (h[0] - q.x - pos.x).hypot(h[1] - q.y - pos.y)).fold(0.0, f64::max);
            (off, pos, rot)
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .filter(|b| b.0 <= 1.3)
        .map(|(_, pos, rot)| (pos, rot))
}

/// A DIP in its turned-pin socket.
fn dip(m: &mut Mesh3d, k: &Lie, holes: &[V3]) {
    let foot = |z: f64| [k.mid[0], k.mid[1], T + z];
    let (len, wid) = (k.half.0 + 1.2, k.half.1);
    // the socket: a bar under each row, joined at both ends
    for side in [-1.0, 1.0] {
        m.add_block(add(foot(0.0), scale(k.across, side * wid)), k.along, (len, 1.2), SOCKET_H, BLACK);
        m.add_block(add(foot(0.0), scale(k.along, side * (len - 0.8))), k.along, (0.8, wid), SOCKET_H - 0.6, BLACK);
    }
    // the chip: its body between the rows, a leg out of its side and down into each socket contact
    let (base, half_w) = (SOCKET_H + 0.5, (wid - 0.65).max(1.5));
    m.add_block(foot(base), k.along, (len - 0.3, half_w), 3.3, [44, 44, 48]);
    for h in holes {
        let side = pcb_core::mesh_build::dot(sub(*h, k.mid), k.across).signum();
        let at = [h[0], h[1], T + SOCKET_H];
        m.add_block(at, k.along, (0.5, 0.14), 2.3, SILVER);
        m.add_block(add(add(foot(base + 1.5), sub([h[0], h[1], 0.0], [k.mid[0], k.mid[1], 0.0])), scale(k.across, -side * 0.35)), k.along, (0.5, 0.45), 0.25, SILVER);
    }
    pin_one(m, k, foot(base + 3.3), len - 0.3, half_w);
}

/// The notch at the end and the dot by pin 1 on a chip's top.
fn pin_one(m: &mut Mesh3d, k: &Lie, top: V3, len: f64, half_w: f64) {
    let pale = [205, 205, 210];
    let up = [0.0, 0.0, 1.0];
    let end = add(top, scale(k.along, -(len - 0.9)));
    m.add_turned(end, up, &[(0.0, 0.8), (0.03, 0.8)], 16, |_, _| [90, 90, 96]);
    m.add_turned(add(add(top, scale(k.along, -(len - 1.0))), scale(k.across, -(half_w - 0.9))), up, &[(0.0, 0.4), (0.04, 0.4)], 12, |_, _| pale);
}

/// A surface-mount chip on its adapter board, the adapter's pins in socket strips.
fn adapter(m: &mut Mesh3d, k: &Lie, holes: &[V3], one_row: bool, fp: Option<&Footprint>) {
    let foot = |z: f64| [k.mid[0], k.mid[1], T + z];
    let len = k.half.0 + 1.2;
    for side in if one_row { &[0.0][..] } else { &[-1.0, 1.0][..] } {
        m.add_block(add(foot(0.0), scale(k.across, side * k.half.1)), k.along, (len, 1.2), SOCKET_H, BLACK);
    }
    let (base, half_w) = (SOCKET_H + 1.2, if one_row { 2.1 } else { k.half.1 + 1.2 });
    m.add_block(foot(base), k.along, (len, half_w), 1.2, [28, 104, 62]);
    for h in holes {
        m.add_rod([h[0], h[1], T + SOCKET_H], [h[0], h[1], T + base + 1.9], 0.25, [214, 176, 58], 8);
    }
    // the chip: its real body when the library has it, in the room between the rows of pins
    let room = (len - 0.4, if one_row { 1.5 } else { (k.half.1 - 1.0).max(1.0) });
    let body = fp.and_then(|f| f.body.as_ref()).filter(|b| b.w > 0.0 && b.h > 0.0).map(|b| (b.w.max(b.h) / 2.0, b.w.min(b.h) / 2.0)).unwrap_or((room.0 * 0.6, room.1 * 0.6));
    let half = (body.0.min(room.0), body.1.min(room.1));
    let top = base + 1.2;
    m.add_block(foot(top), k.along, (half.0 * 0.92, half.1 + 0.6), 0.25, SILVER);
    m.add_block(foot(top + 0.1), k.along, half, 1.2, [44, 44, 48]);
    m.add_turned(add(add(foot(top + 1.3), scale(k.along, -half.0 * 0.65)), scale(k.across, -half.1 * 0.55)), [0.0, 0.0, 1.0], &[(0.0, 0.25), (0.04, 0.25)], 12, |_, _| [205, 205, 210]);
}

/// A module on two female headers: its own board with a chip, the USB socket at pin 1's end and its header pins.
fn module(m: &mut Mesh3d, k: &Lie, holes: &[V3]) {
    let foot = |z: f64| [k.mid[0], k.mid[1], T + z];
    let len = k.half.0 + 1.2;
    for side in [-1.0, 1.0] {
        m.add_block(add(foot(0.0), scale(k.across, side * k.half.1)), k.along, (len, 1.25), HEADER_H, BLACK);
        m.add_block(add(foot(HEADER_H), scale(k.across, side * k.half.1)), k.along, (len, 1.2), 2.4, [48, 48, 52]);
    }
    let base = HEADER_H + 2.4;
    m.add_block(foot(base), k.along, (len + 1.5, k.half.1 + 1.3), 1.4, [30, 85, 150]);
    for h in holes {
        m.add_rod([h[0], h[1], T + base + 1.4], [h[0], h[1], T + base + 2.4], 0.5, SOLDER, 8);
    }
    let side = (k.half.1 * 0.5).min(5.0);
    m.add_block(foot(base + 1.4), k.along, (side, side), 1.1, [40, 40, 44]);
    m.add_block(add(foot(base + 1.4), scale(k.along, -(len - 1.6))), k.along, (3.4, (k.half.1 * 0.55).min(4.0)), 3.0, SILVER);
}

/// A chip resistor or capacitor on the copper side across two holes (z goes down from the face).
fn chip(m: &mut Mesh3d, holes: &[V3], comp: Option<&Component>, size: &str) {
    let (Some(a), Some(b)) = (holes.first(), holes.get(1)) else { return };
    let along = unit(sub(*b, *a)).unwrap_or([1.0, 0.0, 0.0]);
    let (len, wid) = if size.contains("1206") { (1.6, 0.8) } else { (1.0, 0.63) };
    let mid = scale(add(*a, *b), 0.5);
    let body = if comp.is_some_and(|c| c.kind == Kind::Capacitor) { [176, 140, 96] } else { BLACK };
    m.add_block([mid[0], mid[1], -0.85], along, (len * 0.7, wid), 0.7, body);
    for s in [-1.0, 1.0] {
        m.add_block([mid[0] + s * along[0] * len * 0.85, mid[1] + s * along[1] * len * 0.85, -0.87], along, (len * 0.2, wid + 0.02), 0.74, SILVER);
    }
}

/// A resistor, capacitor, coil, diode or LED with its leads bent into two holes; false for any other two-lead part (its footprint says
/// what it looks like).
fn two_lead(m: &mut Mesh3d, p: &StripPart, comp: Option<&Component>, grid: &Grid, fp: Option<&Footprint>) -> bool {
    let Some(c) = comp else { return false };
    let Some((a, b)) = ends(&p.leads) else { return false };
    let (a, b) = (grid.at(a, T), grid.at(b, T));
    let Some(along) = unit(sub(b, a)) else { return false };
    let span = { let d = sub(b, a); d[0].hypot(d[1]) };
    let up = [0.0, 0.0, 1.0];
    let fp_text = c.footprint_name().to_ascii_lowercase();
    // the body the library gives: (length or diameter, width, height)
    let given = fp.and_then(|f| f.body.as_ref().map(|b| (b.clone(), f.height))).filter(|(b, _)| b.w > 0.0);
    let round = given.as_ref().filter(|(b, _)| b.shape == "circle").map(|(b, h)| (b.w, h.unwrap_or(11.0)));
    let rect = given.as_ref().filter(|(b, _)| b.shape != "circle" && b.h > 0.0).map(|(b, h)| (b.w.max(b.h), b.w.min(b.h), *h));
    let lead = |m: &mut Mesh3d, path: &[V3], bend: f64| m.add_tube(&rounded(path, bend), BARE_R, SILVER, 8);
    // two leads straight up into a body that stands on the board: pulled together or apart to where they leave it
    let legs = |m: &mut Mesh3d, half: f64, foot: f64| {
        let mid = scale(add(a, b), 0.5);
        for (h, s) in [(a, -1.0), (b, 1.0)] {
            let top = [mid[0] + along[0] * s * half, mid[1] + along[1] * s * half];
            lead(m, &[h, add(h, [0.0, 0.0, 0.3]), [top[0], top[1], T + foot - 0.3], [top[0], top[1], T + foot + 0.2]], 0.3);
        }
    };
    let mid = { let q = scale(add(a, b), 0.5); [q[0], q[1], T] };
    match c.kind {
        Kind::Led => {
            let colour = led_rgb(comp);
            let r = if fp_text.contains("3mm") { 1.5 } else { 2.5 };
            let foot = if (span - PITCH).abs() < 0.1 { 1.0 } else { 3.0 };
            legs(m, 1.27, foot);
            let dark = colour.map(|x| (f32::from(x) * 0.6) as u8);
            let mut shape = vec![(0.0, r + 0.4), (1.0, r + 0.4), (1.0, r), (r * 1.5 + 1.0, r)];
            shape.extend((1..=6).map(|k| f64::from(k) / 6.0 * std::f64::consts::FRAC_PI_2).map(|t| (r * 1.5 + 1.0 + r * t.sin(), r * t.cos())));
            // the rim's flat on the cathode's side, darker
            m.add_turned(add(mid, [0.0, 0.0, foot]), up, &shape, 24, |i, way| if i == 0 && pcb_core::mesh_build::dot(way, along) > 0.85 { [40, 40, 40] } else if i < 2 { dark } else { colour });
        }
        Kind::Capacitor if electrolytic(comp) => {
            let farads = parse_value(&c.value).unwrap_or(1e-5);
            let (d, h) = round.unwrap_or(if farads < 1e-4 { (5.0, 11.0) } else if farads < 4.7e-4 { (6.3, 11.0) } else if farads < 1e-3 { (8.0, 12.0) } else { (10.0, 16.0) });
            let r = d / 2.0;
            let foot = if (span - d * 0.4).abs() < 1.0 { 0.3 } else { 2.0 };
            legs(m, (d * 0.2).max(1.0), foot);
            let (sleeve, stripe, can) = ([40, 62, 140], [205, 208, 216], [196, 198, 204]);
            let shape = [(0.0, 0.0), (0.0, r * 0.94), (0.4, r), (1.3, r), (1.7, r * 0.95), (2.1, r), (h - 0.3, r), (h, r * 0.9), (h, r * 0.86), (h - 0.1, 0.0)];
            m.add_turned(add(mid, [0.0, 0.0, foot]), up, &shape, 32, |i, way| {
                if i >= 7 {
                    can
                } else if i > 0 && pcb_core::mesh_build::dot(way, along) > 0.93 {
                    stripe
                } else {
                    sleeve
                }
            });
            // the vent's cross in the top
            for d in [along, cross(up, along)] {
                m.add_block(add(mid, [0.0, 0.0, foot + h - 0.09]), d, (r * 0.55, 0.08), 0.05, [120, 122, 128]);
            }
        }
        Kind::Capacitor if rect.is_some() && !fp_text.contains("disc") => {
            // a box film capacitor
            let (len, wid, h) = rect.unwrap_or((7.2, 2.5, None));
            let foot = 0.4;
            legs(m, (span / 2.0).min(len / 2.0 - 0.6), foot);
            m.add_block(add(mid, [0.0, 0.0, foot]), along, (len / 2.0, wid / 2.0), h.unwrap_or(6.5), [150, 44, 40]);
        }
        Kind::Capacitor => {
            // a ceramic disc standing on its edge
            let (r, half_t) = (round.map_or(2.5, |x| x.0 / 2.0).min(4.5), 1.3);
            let low = 1.6;
            legs(m, (span / 2.0).min(r * 0.55), low + r * 0.3);
            let shape = [(-half_t, 0.0), (-half_t, r * 0.55), (-half_t * 0.6, r * 0.88), (0.0, r), (half_t * 0.6, r * 0.88), (half_t, r * 0.55), (half_t, 0.0)];
            m.add_turned(add(mid, [0.0, 0.0, low + r]), cross(up, along), &shape, 24, |_, _| [222, 150, 48]);
        }
        Kind::Inductor if round.is_some() => {
            let (d, h) = round.unwrap_or((8.0, 10.0));
            legs(m, (span / 2.0).min(d * 0.35), 0.3);
            let r = d / 2.0;
            m.add_turned(add(mid, [0.0, 0.0, 0.3]), up, &[(0.0, r), (h * 0.18, r), (h * 0.18, r * 0.9), (h * 0.82, r * 0.9), (h * 0.82, r), (h, r)], 28, |i, _| if i == 2 { [170, 96, 52] } else { [52, 52, 56] });
        }
        Kind::Resistor | Kind::Diode | Kind::Inductor => {
            if p.mount == Mount::Wired {
                // the chip itself with a wire on each end
                let z = T + 0.7;
                lead(m, &[a, [a[0], a[1], z + 0.3], [b[0], b[1], z + 0.3], b], 0.6);
                m.add_block([mid[0], mid[1], z], along, (0.7, 0.63), 0.6, BLACK);
                for s in [-1.0, 1.0] {
                    m.add_block([mid[0] + s * along[0] * 0.9, mid[1] + s * along[1] * 0.9, z - 0.02], along, (0.25, 0.68), 0.64, SILVER);
                }
                return true;
            }
            let glass = c.value.contains("4148") || c.value.to_ascii_uppercase().contains("LL41");
            let (usual, colour) = match c.kind {
                Kind::Diode if glass => ((4.0, 1.9), [214, 112, 44]),
                Kind::Diode => ((5.2, 2.7), [38, 38, 42]),
                Kind::Inductor => ((7.0, 3.0), [70, 140, 85]),
                _ => ((6.3, 2.4), [222, 196, 150]),
            };
            let (len, d) = rect.map_or(usual, |(l, w, _)| (l, w));
            let r = d / 2.0;
            // lying between its holes, or standing on one of them when they are too near for it
            let lying = span >= len + 1.0;
            let (from, axis) = if lying {
                let z = T + 0.3 + r;
                lead(m, &[a, [a[0], a[1], z], [b[0], b[1], z], b], 0.8);
                (add([mid[0], mid[1], z], scale(along, -len / 2.0)), along)
            } else {
                // the marked end (a cathode) up, its lead bent over and down into its hole
                let top = T + 1.0 + len + 1.3;
                lead(m, &[a, [a[0], a[1], top], [b[0], b[1], top], b], 1.0);
                ([a[0], a[1], T + 1.0], up)
            };
            let edge = (r * 0.35).min(len * 0.12);
            let shape = [(0.0, 0.0), (0.0, r * 0.7), (edge * 0.35, r * 0.93), (edge, r), (len - edge, r), (len - edge * 0.35, r * 0.93), (len, r * 0.7), (len, 0.0)];
            m.add_turned(from, axis, &shape, 20, |_, _| colour);
            let mut band = |t: f64, width: f64, colour: [u8; 3]| {
                let r = r + 0.03;
                let base = add(from, scale(axis, len * t - width / 2.0));
                m.add_turned(base, axis, &[(0.0, r * 0.9), (0.0, r), (width, r), (width, r * 0.9)], 20, |_, _| colour);
            };
            match c.kind {
                Kind::Resistor => {
                    for (i, k) in bands(&c.value).iter().flatten().enumerate() {
                        band(if i < 3 { 0.22 + 0.16 * i as f64 } else { 0.8 }, len * 0.085, *k);
                    }
                }
                Kind::Diode => band(0.82, len * 0.14, if glass { [26, 26, 28] } else { [214, 214, 218] }),
                _ => {}
            }
        }
        _ => return false,
    }
    true
}

