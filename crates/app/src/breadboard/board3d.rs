//! "3Dで見る" of the stripboard and perfboard: the layout made into a board the board tab's 3D window can show (`board_of`: the real
//! outline, a land or a strip at each hole, every part's body, and the wires, leads and solder as meshes), and the window itself, drawn
//! by a viewer of its own (`BoardEditor::show_hand_built`). The layers hidden on the board ("表示") are left out here too.
//!
//! Heights are in mm with z = 0 at the copper side's face and `T` at the parts' side's, as in `pcb_core::model3d`.

use super::strip_view::{net_colour, StripHidden};
use super::*;
use crate::board_editor::BoardEditor;
use pcb_core::gerber_view::BoardColors;
use pcb_core::mesh::Mesh3d;
use pcb_core::mesh_build::{add, rounded, scale, sub, unit, V3};
use part_lib::hand_board::{add_part, Block, Grid, HandParts, BARE_R, PITCH, SILVER, SOLDER};
use pcb_core::model::{Board as Pcb, Hole as MountHole, Pad, PadShape, Point, Side, Track};
use pcb_core::model3d::BOARD_THICKNESS as T;
use sch_core::mount::Mount;
use sch_core::strip_print::perf_wires;
use sch_core::stripboard::{holes_along, strip_hole_nets, At, Stock, StripLayout, MOUNT_HOLE_HOLES};
use sch_core::Schematic;

/// The lit net's wires (as the board tab's highlighted copper).
const LIT_NET: [u8; 3] = [255, 60, 170];
/// An insulated wire's radius.
const WIRE_R: f64 = 0.62;
/// How far a lead stands out of the copper side once cut.
const LEAD_END: f64 = -1.5;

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
    let mut b = HandParts { board, blocks: vec![] };
    if !s.hidden.parts {
        for p in &l.parts {
            add_part(&mut b, p, s.sch, s.library, &grid, &way_on);
        }
    }
    let HandParts { board, blocks } = b;
    let wires = wires(l, s, &grid, &nets, &blocks, strip);
    Built { board, wires }
}

/// How a part goes on, for the line under its name in the 3D window.
fn way_on(m: &Mount, footprint: &str) -> String {
    match m {
        Mount::Socket { pins, .. } => i18n::trf!("{} ピンのソケットに差す", pins),
        Mount::Adapter { package, pins, .. } => i18n::trf!("{} を {} ピンの変換基板に載せる", package, pins),
        Mount::Module { name, .. } => i18n::trf!("{} をピンソケットに差す", name),
        Mount::Back { size } => i18n::trf!("{} (裏にはんだ付け)", size),
        Mount::Leaded => i18n::tr("足つきの同じ値の部品").to_string(),
        _ if footprint.is_empty() => i18n::tr("足つきの部品").to_string(),
        _ => footprint.to_string(),
    }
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
