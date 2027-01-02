//! "3Dで見る" of the stripboard and perfboard: the layout made into a board the board tab's 3D window can show (`board_of`: the real
//! outline, a land or a strip at each hole, every part's body, and the wires, leads and solder as meshes), and the window itself, drawn
//! by a viewer of its own (`BoardEditor::show_hand_built`). The layers hidden on the board ("表示") are left out here too.
//!
//! Heights are in mm with z = 0 at the copper side's face and `T` at the parts' side's, as in `pcb_core::model3d`.

use super::looks::{electrolytic, ends, led_colour};
use super::strip_view::{net_colour, StripHidden};
use super::*;
use crate::board_editor::BoardEditor;
use pcb_core::footprints::Footprint;
use pcb_core::gerber_view::BoardColors;
use pcb_core::mesh::Mesh3d;
use pcb_core::mesh_build::{add, cross, rounded, scale, sub, unit, V3};
use pcb_core::model::{Board as Pcb, Hole as MountHole, Pad, PadShape, Part, Point, Side, Track};
use pcb_core::model3d::BOARD_THICKNESS as T;
use sch_core::mount::Mount;
use sch_core::strip_print::perf_wires;
use sch_core::stripboard::{holes_along, strip_hole_nets, At, Stock, StripLayout, StripPart, MOUNT_HOLE_HOLES};
use sch_core::{Component, Kind, Schematic};

const PITCH: f64 = 2.54;
const SILVER: [u8; 3] = [200, 202, 208];
const SOLDER: [u8; 3] = [176, 180, 188];
const BLACK: [u8; 3] = [30, 30, 34];
/// The lit net's wires (as the board tab's highlighted copper).
const LIT_NET: [u8; 3] = [255, 60, 170];
/// A tinned wire's and a lead's radius, an insulated wire's.
const BARE_R: f64 = 0.3;
const WIRE_R: f64 = 0.62;
/// How far a lead stands out of the copper side once cut.
const LEAD_END: f64 = -1.5;
/// A turned-pin socket's height, and a female header's (a module's).
const SOCKET_H: f64 = 4.2;
const HEADER_H: f64 = pcb_core::model3d::SOCKET_HEIGHT;

/// What the board is made of besides its layout.
pub(super) struct Source<'a> {
    pub sch: &'a Schematic,
    pub library: &'a [part_lib::PartDef],
    pub stock: Option<Stock>,
    /// The board's size asked for (mm), when it is not one sold as it is.
    pub size: Option<(f32, f32)>,
    pub mount_holes: bool,
    pub hidden: StripHidden,
}

/// The board for the 3D window, and its wires, leads and solder (each with its net, to light it).
pub(super) struct Built {
    pub board: Pcb,
    pub wires: Vec<(String, Mesh3d)>,
}

/// Where the holes are on the board (mm, y up).
struct Grid {
    left: f64,
    top: f64,
}

impl Grid {
    fn xy(&self, row: f64, col: f64) -> (f64, f64) {
        (self.left + col * PITCH, self.top - row * PITCH)
    }

    fn at(&self, a: At, z: f64) -> V3 {
        let (x, y) = self.xy(f64::from(a.0), f64::from(a.1));
        [x, y, z]
    }
}

fn rgb(c: Color32) -> [u8; 3] {
    [c.r(), c.g(), c.b()]
}

/// The outline's size, where its holes are and how many (columns, rows): a board sold as it is, one of a size asked for when the layout
/// fits it, else the layout with an edge of one hole's pitch.
fn sheet(l: &StripLayout, s: &Source) -> ((f64, f64), Grid, (u16, u16)) {
    let used = l.extent();
    let fits = |(c, r): (u16, u16)| used.0 <= c && used.1 <= r;
    let sized = s.stock.map(|b| (b.mm(), b.holes())).or(s.size.map(|(w, h)| ((w, h), (holes_along(w), holes_along(h))))).filter(|b| fits(b.1));
    let (cols, rows) = sized.map_or((l.cols.max(1), l.rows.max(1)), |b| b.1);
    let (across, down) = (f64::from(cols - 1) * PITCH, f64::from(rows - 1) * PITCH);
    let (w, h) = sized.map_or((across + 2.0 * PITCH, down + 2.0 * PITCH), |b| (f64::from(b.0 .0), f64::from(b.0 .1)));
    // the grid in the middle of the board
    ((w, h), Grid { left: (w - across) / 2.0, top: h - (h - down) / 2.0 }, (cols, rows))
}

/// The layout as a board to show. `strip`: copper strips on one side only (a stripboard), else a land round every hole.
pub(super) fn board_of(l: &StripLayout, s: &Source, strip: bool) -> Built {
    let ((w, h), grid, (cols, rows)) = sheet(l, s);
    let mut board = Pcb::new("hand_built", w, h);
    let stock = s.stock.filter(|b| b.holes() == (cols, rows));
    let mounts: Vec<(f64, f64)> = match stock {
        Some(b) => b.mounts().into_iter().map(|(r, c)| grid.xy(f64::from(r), f64::from(c))).collect(),
        // an M3 hole on the second hole in from each corner (`StripOptions::keepout`)
        None if s.mount_holes && cols > 2 * MOUNT_HOLE_HOLES && rows > 2 * MOUNT_HOLE_HOLES => {
            [(1, 1), (1, cols - 2), (rows - 2, 1), (rows - 2, cols - 2)].map(|(r, c)| grid.xy(f64::from(r), f64::from(c))).to_vec()
        }
        None => vec![],
    };
    let no_hole = stock.map(Stock::missing).unwrap_or_default();
    let clear = |x: f64, y: f64| mounts.iter().all(|m| (m.0 - x).hypot(m.1 - y) > 2.7);
    let nets = strip_hole_nets(s.sch, l);
    let mut owner: BTreeMap<At, (&str, &str)> = BTreeMap::new();
    for p in &l.parts {
        for (pin, a) in &p.leads {
            owner.insert(*a, (&p.refdes, pin));
        }
    }
    for r in 0..rows {
        for c in 0..cols {
            let (x, y) = grid.xy(f64::from(r), f64::from(c));
            if no_hole.contains(&(r, c)) || !clear(x, y) {
                continue;
            }
            // (on a stripboard the strip is the copper: the pad is only the hole)
            let mut pad = Pad::new(Point::new(x, y), PadShape::Circle { d: if strip { 0.9 } else { 1.9 } }, Some(1.0), Side::Top);
            if let Some((part, pin)) = owner.get(&(r, c)) {
                (pad.refdes, pad.pin) = (part.to_string(), pin.to_string());
            }
            pad.net = nets.get(&(r, c)).cloned().unwrap_or_default();
            board.pads.push(pad);
        }
    }
    board.holes = mounts.iter().map(|m| MountHole::new(Point::new(m.0, m.1), 3.2)).collect();
    if strip {
        for (r, a, b) in l.pieces() {
            // (the strips' round ends add 0.4 of a pitch) the strips run to the board's edge; a cut (a drilled-out hole) leaves a gap round its hole
            let reach = |c: u16, cut: bool, side: f64| f64::from(c) + side * if cut { 0.2 } else { 0.5 };
            let from = grid.xy(f64::from(r), reach(a, a > 0, -1.0));
            let to = grid.xy(f64::from(r), reach(b, b + 1 < l.cols, 1.0));
            board.tracks.push(Track { side: Side::Bottom, a: Point::new(from.0, from.1), b: Point::new(to.0, to.1), width: 2.0 });
        }
    }
    let mut blocks: Vec<Block> = vec![];
    if !s.hidden.parts {
        for p in &l.parts {
            add_part(&mut board, &mut blocks, p, s, &grid);
        }
    }
    let wires = wires(l, s, &grid, &nets, &blocks, strip);
    Built { board, wires }
}

/// The room a part takes over the board: its corners and its height above it (a wire on top goes over it).
struct Block {
    lo: (f64, f64),
    hi: (f64, f64),
    height: f64,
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

/// The parts alone on a board of their own, to see which run into each other (`clash`).
pub(super) fn parts_of(l: &StripLayout, sch: &Schematic, library: &[part_lib::PartDef]) -> Pcb {
    let s = Source { sch, library, stock: None, size: None, mount_holes: false, hidden: StripHidden::default() };
    let ((w, h), grid, _) = sheet(l, &s);
    let mut board = Pcb::new("hand_built", w, h);
    for p in &l.parts {
        for (pin, a) in &p.leads {
            let (x, y) = grid.xy(f64::from(a.0), f64::from(a.1));
            let mut pad = Pad::new(Point::new(x, y), PadShape::Circle { d: 1.9 }, Some(1.0), Side::Top);
            (pad.refdes, pad.pin) = (p.refdes.clone(), pin.clone());
            board.pads.push(pad);
        }
    }
    let mut blocks = vec![];
    for p in &l.parts {
        add_part(&mut board, &mut blocks, p, &s, &grid);
    }
    board
}

/// Adds a part's body (a mesh made here, or the board tab's shape for its footprint).
fn add_part(board: &mut Pcb, blocks: &mut Vec<Block>, p: &StripPart, s: &Source, grid: &Grid) {
    if p.leads.is_empty() {
        return;
    }
    let comp = s.sch.part(&p.refdes);
    let holes: Vec<V3> = p.leads.iter().map(|(_, a)| grid.at(*a, T)).collect();
    let fp_name = comp.map(Component::footprint_name).unwrap_or_default();
    let def = comp.and_then(|c| c.custom.as_ref()).and_then(|k| part_lib::part_for(s.library, Some(&k.name), &fp_name));
    let fp = def.and_then(|d| d.footprint().ok()).or_else(|| pcb_core::footprints::get(&fp_name));
    let value = comp.map(|c| c.value.clone()).unwrap_or_default();
    let mut mesh = Mesh3d::default();
    let what: String;
    let mut bottom = false;
    match &p.mount {
        Mount::Socket { pins, .. } => {
            dip(&mut mesh, &lie(&holes), &holes);
            what = i18n::trf!("{} ピンのソケットに差す", pins);
        }
        Mount::Adapter { package, pins, width, .. } => {
            adapter(&mut mesh, &lie(&holes), &holes, *width == 0, fp.as_ref());
            what = i18n::trf!("{} を {} ピンの変換基板に載せる", package, pins);
        }
        Mount::Module { name, .. } => {
            module(&mut mesh, &lie(&holes), &holes);
            what = i18n::trf!("{} をピンソケットに差す", name);
        }
        Mount::Back { size } => {
            chip(&mut mesh, &holes, comp, size);
            bottom = true;
            what = i18n::trf!("{} (裏にはんだ付け)", size);
        }
        Mount::Direct | Mount::Leaded | Mount::Wired => {
            // a lead part's own size only when it is the part that goes on (a chip's leaded twin has the usual size)
            let own = fp.as_ref().filter(|_| p.mount == Mount::Direct);
            if holes.len() == 2 && two_lead(&mut mesh, p, comp, grid, own) {
                what = if p.mount == Mount::Leaded { i18n::tr("足つきの同じ値の部品").to_string() } else if fp_name.is_empty() { i18n::tr("足つきの部品").to_string() } else { fp_name.clone() };
            } else {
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
    let name = format!("{what} ({})", p.refdes);
    board.models3d.insert(name.clone(), mesh);
    board.parts.push(Part { refdes: p.refdes.clone(), value, footprint: name, pos: Point::new(mid[0], mid[1]), rot: 0, side: if bottom { Side::Bottom } else { Side::Top } });
}

/// A part straight in the board with the board tab's shape for its footprint: where the footprint's pads fall on its holes the body of
/// the library (its data sheet's size, its maker's shape), else one guessed from the holes.
#[allow(clippy::too_many_arguments)]
fn as_footprint(board: &mut Pcb, blocks: &mut Vec<Block>, p: &StripPart, holes: &[V3], fp_name: &str, value: String, fp: Option<Footprint>, model: Option<Mesh3d>) {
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
            let colour = rgb(led_colour(comp));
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
            let farads = sim_core::parse_value(&c.value).unwrap_or(1e-5);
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
                    for (i, k) in super::bands(&c.value).iter().flatten().enumerate() {
                        band(if i < 3 { 0.22 + 0.16 * i as f64 } else { 0.8 }, len * 0.085, rgb(*k));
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

/// The distance between two straight runs seen from above (0 where they cross).
fn apart(a: (V3, V3), b: (V3, V3)) -> f64 {
    let p = |v: V3| Point::new(v[0], v[1]);
    pcb_core::drc::seg_seg(p(a.0), p(a.1), p(b.0), p(b.1))
}

/// Whether the run from `a` to `b` passes over the block (its first and last 1.3 mm do not count: a wire may start beside a part).
fn over(k: &Block, a: V3, b: V3) -> bool {
    let Some(d) = unit(sub(b, a)) else { return false };
    let len = { let d = sub(b, a); d[0].hypot(d[1]) };
    let n = ((len - 2.6) / 0.5).ceil().max(0.0) as usize;
    (0..=n).map(|i| add(a, scale(d, (1.3 + 0.5 * i as f64).min(len - 1.3).max(len.min(2.6) / 2.0)))).any(|q| q[0] > k.lo.0 && q[0] < k.hi.0 && q[1] > k.lo.1 && q[1] < k.hi.1)
}

/// The wires on both sides, the leads' ends through the board and the solder round everything in a hole.
fn wires(l: &StripLayout, s: &Source, grid: &Grid, nets: &BTreeMap<At, String>, blocks: &[Block], strip: bool) -> Vec<(String, Mesh3d)> {
    let mut out: Vec<(String, Mesh3d)> = vec![];
    let net_of = |a: At| nets.get(&a).cloned().unwrap_or_default();
    let mut soldered: BTreeSet<At> = BTreeSet::new();
    let shown = |k: &sch_core::stripboard::Link| !s.hidden.link(k);
    // the insulated wires, each above (or below) those it crosses
    let mut laid: Vec<(bool, (V3, V3), f64)> = vec![];
    for k in l.links.iter().filter(|k| shown(k)) {
        let (a, b) = (grid.at(k.a, 0.0), grid.at(k.b, 0.0));
        soldered.extend([k.a, k.b]);
        let mut m = Mesh3d::default();
        if k.tinned && !k.back {
            let z = T + BARE_R + 0.05;
            m.add_tube(&rounded(&[[a[0], a[1], LEAD_END], [a[0], a[1], z], [b[0], b[1], z], [b[0], b[1], LEAD_END]], 0.4), BARE_R, SILVER, 8);
            out.push((k.net.clone(), m));
            continue;
        }
        // (over a low part or a chip in its socket; one higher than that it goes round or under, drawn straight)
        let clear = if k.back { 0.0 } else { blocks.iter().filter(|q| q.height < 12.0 && over(q, a, b)).map(|q| q.height).fold(0.0, f64::max) };
        let mut lift = clear + WIRE_R + if k.back { 0.9 } else { 0.15 };
        while let Some(z) = laid.iter().filter(|(back, seg, z)| *back == k.back && (z - lift).abs() < 2.0 * WIRE_R && apart(*seg, (a, b)) < 2.0 * WIRE_R).map(|x| x.2).reduce(f64::max) {
            lift = z + 2.0 * WIRE_R + 0.05;
        }
        laid.push((k.back, (a, b), lift));
        let (z, start, end) = if k.back { (-lift, -0.5, T + 0.2) } else { (T + lift, T + 0.1, LEAD_END) };
        let (top_a, top_b) = ([a[0], a[1], z], [b[0], b[1], z]);
        m.add_tube(&rounded(&[[a[0], a[1], start], top_a, top_b, [b[0], b[1], start]], 1.2), WIRE_R, rgb(net_colour(&k.net)), 10);
        for p in [a, b] {
            m.add_rod([p[0], p[1], end.min(start)], [p[0], p[1], end.max(start)], BARE_R, SILVER, 8);
        }
        out.push((k.net.clone(), m));
    }
    // the bare wires on the copper side of a perfboard
    if !strip && !s.hidden.bare {
        for (a, b) in perf_wires(l) {
            let mut m = Mesh3d::default();
            m.add_rod(grid.at(a, -BARE_R - 0.05), grid.at(b, -BARE_R - 0.05), BARE_R, SILVER, 8);
            soldered.extend([a, b]);
            out.push((net_of(a), m));
        }
    }
    // the supplies off the board: a wire from the hole over the board's left edge
    for (_, net, a) in l.off.iter().flat_map(|(_, v)| v) {
        if s.hidden.top {
            break;
        }
        let h = grid.at(*a, 0.0);
        let clear = blocks.iter().filter(|q| q.height < 12.0 && over(q, h, [-12.0, h[1], 0.0])).map(|q| q.height).fold(0.0, f64::max);
        let z = T + clear + 2.2;
        let mut m = Mesh3d::default();
        m.add_tube(&rounded(&[[h[0], h[1], T + 0.1], [h[0], h[1], z], [-4.0, h[1], z], [-14.0, h[1], z - 3.0]], 1.5), WIRE_R, rgb(net_colour(net)), 10);
        m.add_rod([h[0], h[1], LEAD_END], [h[0], h[1], T + 0.1], BARE_R, SILVER, 8);
        soldered.insert(*a);
        out.push((net.clone(), m));
    }
    // the parts' leads through the board, and the solder
    if !s.hidden.parts {
        for p in &l.parts {
            for (_, a) in &p.leads {
                soldered.insert(*a);
                if !matches!(p.mount, Mount::Back { .. }) {
                    let mut m = Mesh3d::default();
                    m.add_rod(grid.at(*a, LEAD_END), grid.at(*a, T), BARE_R, SILVER, 8);
                    out.push((net_of(*a), m));
                }
            }
        }
    }
    for a in soldered {
        let mut m = Mesh3d::default();
        m.add_turned(grid.at(a, 0.0), [0.0, 0.0, -1.0], &[(0.0, 0.9), (0.18, 0.78), (0.45, 0.55), (0.85, 0.4), (1.15, 0.31)], 12, |_, _| SOLDER);
        out.push((net_of(a), m));
    }
    out
}

/// The 3D window's own state in the prototype tab.
#[derive(Default)]
pub struct Board3d {
    viewer: Option<Box<BoardEditor>>,
    /// What the board in the viewer was made for.
    key: Option<Key>,
    wires: Vec<(String, Mesh3d)>,
    /// The net the wires were last coloured for.
    lit: Option<String>,
}

type Key = (u64, BoardKind, Option<Stock>, Option<(f32, f32)>, bool, StripHidden, StripLayout);

/// The wires as meshes, those of the lit net in its colour.
fn coloured(wires: &[(String, Mesh3d)], lit: Option<&str>) -> Vec<Mesh3d> {
    wires
        .iter()
        .map(|(net, m)| {
            let mut m = m.clone();
            if lit == Some(net.as_str()) {
                m.palette.fill(LIT_NET);
            }
            m
        })
        .collect()
}

impl BreadboardView {
    /// "3Dで見る": opens the window (or brings up to date the one open). The viewer is handed back, to set its view (`--proto-3d-cam`).
    pub(crate) fn open_board3d(&mut self) -> &mut BoardEditor {
        let v = self.three.viewer.get_or_insert_with(|| {
            let mut v = Box::new(BoardEditor::default());
            // (only what the 3D window says from now on is passed on)
            v.status.clear();
            v
        });
        v.open_view3d();
        self.three.key = None;
        v
    }

    /// The 3D window of the stripboard or perfboard, when it is open: the board made again whenever the layout changed.
    pub(crate) fn board3d_window(&mut self, ctx: &egui::Context, sch: &mut SchEditor) {
        if self.kind == BoardKind::Breadboard || !self.three.viewer.as_ref().is_some_and(|v| v.view3d_state().0) {
            return;
        }
        let l = self.strip_shown(sch);
        if l.parts.is_empty() {
            return;
        }
        let strip = self.kind == BoardKind::Stripboard;
        let stock = sch.strip_stock.filter(|_| !strip);
        let key = (sch.rev, self.kind, stock, sch.strip_size, sch.strip_mount_holes, self.strip.hidden, l);
        let clash = self.strip_checks(sch, &key.6).clashes;
        let picked = self.picked.clone();
        let three = &mut self.three;
        let Some(v) = three.viewer.as_mut() else { return };
        if three.key.as_ref() != Some(&key) {
            let src = Source { sch: &sch.sch, library: &sch.library, stock, size: sch.strip_size, mount_holes: sch.strip_mount_holes, hidden: self.strip.hidden };
            let Built { board, wires } = board_of(&key.6, &src, strip);
            three.wires = wires;
            three.lit = v.view3d_state().1.map(String::from);
            // a stripboard is brown with bare copper strips; a perfboard green with tinned lands
            let colors = if strip { BoardColors { bare: [176, 140, 92], open: [196, 120, 70], masked: [196, 120, 70] } } else { BoardColors { open: [196, 200, 206], ..Default::default() } };
            v.show_hand_built(board, coloured(&three.wires, three.lit.as_deref()), colors, clash.into_iter().map(|c| (c.a, c.b)).collect());
            three.key = Some(key);
        }
        if v.view3d_state().1 != three.lit.as_deref() {
            three.lit = v.view3d_state().1.map(String::from);
            v.set_view3d_others(coloured(&three.wires, three.lit.as_deref()));
        }
        v.linked = crate::link::Focus { net: sch.focus().net, ..crate::link::Focus::of_parts(picked.into_iter().collect()) };
        v.view3d_window(ctx);
        if let Some(r) = v.take_view3d_pick() {
            self.picked = Some(r);
        }
        // what it has to say (a picture saved, why it could not) and the guide it asks for go where the tab's own go
        if !v.status.is_empty() {
            sch.status = std::mem::take(&mut v.status);
        }
        if let Some(h) = v.help_request.take() {
            sch.help_request = Some(h);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sch_core::stripboard::{Link, StripOptions};

    fn source<'a>(sch: &'a Schematic, stock: Option<Stock>) -> Source<'a> {
        Source { sch, library: &[], stock, size: None, mount_holes: false, hidden: StripHidden::default() }
    }

    fn sample(name: &str) -> SchEditor {
        let mut ed = SchEditor::default();
        ed.load_path(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples").join(name));
        ed
    }

    /// A perfboard sold as it is: its real outline, a land at each of its holes, its mounting holes, every part with a body, and each
    /// part's leads at the holes of the layout.
    #[test]
    fn a_perfboard_is_built_with_every_part_on_its_holes() {
        let ed = sample("ne555_blinker.schjson");
        let stock = Stock::C;
        let l = sch_core::perfboard::perf_layout_with(&ed.sch, StripOptions::for_board(None, Some(stock), false));
        let b = board_of(&l, &Source { library: &ed.library, ..source(&ed.sch, Some(stock)) }, false);
        let (lo, hi) = b.board.bounds().unwrap();
        assert!((hi.x - lo.x - 72.0).abs() < 1e-6 && (hi.y - lo.y - 47.5).abs() < 0.01);
        assert_eq!((b.board.pads.len(), b.board.holes.len()), (stock.count(), 4));
        assert_eq!(b.board.parts.len(), l.parts.len());
        let boxes = pcb_core::model3d::part_boxes(&b.board);
        let meshes = pcb_core::model3d::part_meshes(&b.board);
        for (i, p) in b.board.parts.iter().enumerate() {
            assert!(boxes.iter().any(|x| x.part == i) || meshes.iter().any(|m| m.part == i && !m.mesh.triangles.is_empty()), "{} has no body", p.refdes);
        }
        // the meshes reach down to their holes, and stand on the board's face
        for m in &meshes {
            let (lo, hi) = m.mesh.bounds().unwrap();
            let part = l.parts.iter().find(|p| p.refdes == m.refdes).unwrap();
            for (_, a) in &part.leads {
                let pad = b.board.pads.iter().find(|q| q.refdes == m.refdes && (q.pos.x - (72.0 - 26.0 * PITCH) / 2.0 - f64::from(a.1) * PITCH).abs() < 1e-3).unwrap();
                assert!(pad.pos.x > lo[0] - 0.5 && pad.pos.x < hi[0] + 0.5 && pad.pos.y > lo[1] - PITCH * 20.0, "{}", m.refdes);
            }
            assert!((lo[2] - T).abs() < 0.2 && hi[2] > T + 1.0, "{}: {lo:?} {hi:?}", m.refdes);
        }
    }

    /// Two insulated wires that cross on top do not run through each other, and a hidden layer is not built.
    #[test]
    fn crossing_wires_are_laid_one_over_the_other() {
        let sch = Schematic::default();
        let l = StripLayout { rows: 11, cols: 11, perf: true, links: vec![Link::new((5, 0), (5, 10), "A"), Link::new((0, 5), (10, 5), "B")], ..Default::default() };
        let tops = |s: &Source| -> Vec<f64> { board_of(&l, s, false).wires.iter().filter(|(n, _)| n == "A" || n == "B").map(|(_, m)| m.bounds().unwrap().1[2]).filter(|z| *z > T).collect() };
        let z = tops(&source(&sch, None));
        assert_eq!(z.len(), 2);
        assert!((z[1] - z[0]).abs() >= 2.0 * WIRE_R, "{z:?}");
        assert!(tops(&Source { hidden: StripHidden { top: true, ..Default::default() }, ..source(&sch, None) }).is_empty());
    }

    /// A stripboard: the strips on the copper side only, a gap at each cut.
    #[test]
    fn a_stripboard_has_its_strips_with_the_cuts() {
        let sch = Schematic::default();
        let l = StripLayout { rows: 2, cols: 10, cuts: [(0, 4)].into(), links: vec![Link::new((0, 0), (1, 9), "A")], ..Default::default() };
        let b = board_of(&l, &source(&sch, None), true);
        assert_eq!(b.board.tracks.len(), 3, "the cut row in two pieces, the other whole");
        assert!(b.board.tracks.iter().all(|t| t.side == Side::Bottom));
        let pv = pcb_core::gerber_view::Preview::from_files(&pcb_core::export::fab_files(&b.board), 400).unwrap();
        let cut = b.board.pads.iter().map(|p| p.pos).find(|p| (p.x - 5.0 * PITCH).abs() < 1e-6 && p.y > 1.5 * PITCH).unwrap();
        assert!(!pv.copper_at(Side::Bottom, Point::new(cut.x + 0.8, cut.y)) && pv.copper_at(Side::Bottom, Point::new(cut.x + PITCH + 0.8, cut.y)));
        assert!(!pv.copper_at(Side::Top, Point::new(cut.x + PITCH + 0.8, cut.y)), "no copper on the parts' side");
    }

    /// The window opens on the perfboard, draws, and follows a change of the layout.
    #[test]
    fn the_window_shows_the_board_and_follows_the_layout() {
        let mut ed = sample("ne555_blinker.schjson");
        let mut view = BreadboardView { kind: BoardKind::Perfboard, ..Default::default() };
        view.open_board3d().view3d_use_gpu(false);
        let ctx = egui::Context::default();
        let frame = |view: &mut BreadboardView, ed: &mut SchEditor| {
            let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1200.0, 800.0))), ..Default::default() };
            let mut out = ctx.run_ui(input, |ui| view.board3d_window(ui.ctx(), ed));
            out.textures_delta.clear();
        };
        frame(&mut view, &mut ed);
        let pads = |v: &BreadboardView| v.three.viewer.as_ref().unwrap().board.pads.len();
        let before = pads(&view);
        assert!(before > 0);
        ed.strip_stock = Some(Stock::C);
        frame(&mut view, &mut ed);
        assert_eq!(pads(&view), Stock::C.count());
        // a net lit in the window: its wires take the colour, the others keep theirs
        view.three.viewer.as_mut().unwrap().set_view3d_net("GND");
        frame(&mut view, &mut ed);
        assert_eq!(view.three.lit.as_deref(), Some("GND"));
        let shown = coloured(&view.three.wires, view.three.lit.as_deref());
        for ((net, _), m) in view.three.wires.iter().zip(&shown) {
            assert_eq!(net == "GND", m.palette.contains(&LIT_NET), "{net}");
        }
        assert!(view.three.wires.iter().any(|w| w.0 == "GND"));
    }
}
