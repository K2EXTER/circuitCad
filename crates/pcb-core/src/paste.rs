//! Solder paste: the openings of the stencil, for boards soldered in an oven or on a hot plate.
//!
//! Every surface-mount pad of a part that is fitted gets an opening the size of its copper (`Rules::paste_shrink` takes a little off
//! each side). A heat pad (the exposed pad of a QFN, the tab of a power part) gets a grid of small windows that cover
//! `Rules::paste_cover` percent of it: one big opening would put so much solder there that the part floats on it and its pins do not
//! touch, and the gases of the flux would have no way out. No paste: pads with a hole (soldered by hand), test points, fiducials,
//! pads of no part, parts that are not fitted (`Board::unfitted`) and the ones chosen by hand (`Board::no_paste`).

use crate::model::*;

/// A pad of a part with three or more pads that is this big (mm²) and more than twice as big as the others gets windows.
const WINDOWED_AREA: f64 = 2.0;
/// The pitch (mm) the windows of a heat pad come close to.
const WINDOW_PITCH: f64 = 1.5;
/// The narrowest web (mm) between two windows: a thinner strip of steel bends.
const MIN_WEB: f64 = 0.2;
/// An opening lets go of its paste well when its area is at least this part of its walls' area (the usual rule of thumb).
pub const MIN_AREA_RATIO: f64 = 0.66;

/// One opening of the stencil.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Opening {
    pub at: Point,
    pub shape: PadShape,
    /// Index into `Board::pads`.
    pub pad: usize,
}

/// Whether paste goes on the pad at all.
fn pasted(board: &Board, p: &Pad) -> bool {
    p.drill.is_none()
        && p.mask_open == 0.0
        && !p.refdes.is_empty()
        && !board.no_paste.contains(&p.refdes)
        && board.parts.iter().any(|q| q.refdes == p.refdes && crate::assembly::is_mounted(board, q))
}

/// The windows over a heat pad, or none when none fits inside it.
fn windows(shape: &PadShape, cover: f64) -> Vec<(Point, PadShape)> {
    let (lo, hi) = shape.bounds();
    let (w, h) = (hi.x - lo.x, hi.y - lo.y);
    let k = cover.sqrt();
    // as many as come near the pitch, fewer when the web between them would get thin
    let count = |len: f64| {
        let n = (len / WINDOW_PITCH).round().max(2.0);
        n.min((len * (1.0 - k) / MIN_WEB).floor()).max(1.0) as usize
    };
    let (nx, ny) = (count(w), count(h));
    let (px, py) = (w / nx as f64, h / ny as f64);
    let (ww, wh) = (px * k, py * k);
    let mut out = vec![];
    for j in 0..ny {
        for i in 0..nx {
            let c = Point::new(lo.x + px * (i as f64 + 0.5), lo.y + py * (j as f64 + 0.5));
            // (a window over the edge of a round or cut pad would print paste beside it)
            if [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)].iter().all(|(a, b)| shape.contains(c.x + a * ww / 2.0, c.y + b * wh / 2.0, 0.0)) {
                out.push((c, PadShape::Rect { w: ww, h: wh }));
            }
        }
    }
    out
}

/// The openings of the stencil of one side (`Top` or `Bottom`).
pub fn openings(board: &Board, side: Side) -> Vec<Opening> {
    let big: Vec<usize> = crate::drc::pads_standing_out(board, WINDOWED_AREA).into_iter().map(|(i, _)| i).collect();
    let cover = (board.rules.paste_cover / 100.0).clamp(0.1, 1.0);
    let mut out = vec![];
    for (i, p) in board.pads.iter().enumerate().filter(|(_, p)| p.side == side && pasted(board, p)) {
        if cover < 1.0 && big.contains(&i) {
            let w = windows(&p.shape, cover);
            if !w.is_empty() {
                out.extend(w.into_iter().map(|(c, shape)| Opening { at: Point::new(p.pos.x + c.x, p.pos.y + c.y), shape, pad: i }));
                continue;
            }
        }
        // never shrunk to less than half the pad's width
        let (w, h) = p.shape.size();
        let shrink = board.rules.paste_shrink.clamp(0.0, w.min(h) / 4.0);
        let shape = if shrink > 0.0 { p.shape.grown(-shrink) } else { p.shape };
        if shape.area() > 0.0 {
            out.push(Opening { at: p.pos, shape, pad: i });
        }
    }
    out
}

impl Opening {
    /// Its area over the area of its walls in a stencil `thick` mm thick: under `MIN_AREA_RATIO` the paste tends to stay in it.
    pub fn area_ratio(&self, thick: f64) -> f64 {
        let around: f64 = match &self.shape {
            PadShape::Poly(p) => {
                let pts = p.points();
                (0..pts.len()).map(|i| pts[i].dist(pts[(i + 1) % pts.len()])).sum()
            }
            s => {
                let (w, h) = s.size();
                2.0 * (w + h) - (8.0 - 2.0 * std::f64::consts::PI) * s.corner_radius()
            }
        };
        if around * thick > 0.0 { self.shape.area() / (around * thick) } else { f64::INFINITY }
    }
}

/// The openings of both sides that are too small for the stencil's thickness (`Rules::stencil_thickness`).
pub fn too_small(board: &Board) -> Vec<Opening> {
    [Side::Top, Side::Bottom].into_iter().flat_map(|s| openings(board, s)).filter(|o| o.area_ratio(board.rules.stencil_thickness) < MIN_AREA_RATIO - 1e-9).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gerber_view::{parse_gerber, Prim};

    fn part(r: &str, fp: &str, x: f64) -> Part {
        Part { refdes: r.into(), value: "1k".into(), footprint: fp.into(), pos: Point::new(x, 10.0), rot: 0, side: Side::Top }
    }

    fn board() -> Board {
        let mut b = Board::new("demo", 60.0, 30.0);
        for p in [part("R1", "R_0805", 5.0), part("R2", "R_0805", 12.0), part("J1", "PinHeader_1x2", 20.0)] {
            b.set_part(p).unwrap();
        }
        b
    }

    /// A chip with four small pads round a big one.
    fn with_heat_pad(shape: PadShape) -> Board {
        let mut b = board();
        b.parts.push(part("U1", "QFN", 40.0));
        for (k, (x, y)) in [(-3.0, 0.0), (3.0, 0.0), (0.0, 3.0), (0.0, -3.0)].into_iter().enumerate() {
            let mut p = Pad::new(Point::new(40.0 + x, 10.0 + y), PadShape::Rect { w: 0.6, h: 0.3 }, None, Side::Top);
            (p.refdes, p.pin) = ("U1".into(), (k + 1).to_string());
            b.pads.push(p);
        }
        let mut p = Pad::new(Point::new(40.0, 10.0), shape, None, Side::Top);
        (p.refdes, p.pin) = ("U1".into(), "5".into());
        b.pads.push(p);
        b
    }

    #[test]
    fn paste_goes_on_the_surface_mount_pads_of_the_parts_that_are_fitted() {
        let mut b = board();
        assert_eq!(openings(&b, Side::Top).len(), 4, "two resistors; the header has holes");
        assert!(openings(&b, Side::Bottom).is_empty());
        b.unfitted.push("R2".into());
        assert_eq!(openings(&b, Side::Top).len(), 2);
        b.no_paste.push("R1".into());
        assert!(openings(&b, Side::Top).is_empty());
    }

    #[test]
    fn a_heat_pad_gets_windows_that_cover_the_part_asked_for() {
        for (shape, least) in [(PadShape::Rect { w: 3.2, h: 3.2 }, 0.649), (PadShape::default_round(4.0, 2.4), 0.649), (PadShape::Circle { d: 5.0 }, 0.25)] {
            let b = with_heat_pad(shape);
            let pad = b.pads.len() - 1;
            let w: Vec<Opening> = openings(&b, Side::Top).into_iter().filter(|o| o.pad == pad).collect();
            let covered = w.iter().map(|o| o.shape.area()).sum::<f64>() / (shape.size().0 * shape.size().1);
            assert!(w.len() >= 4 && covered > least && covered < 0.651, "{shape:?}: {} windows, {covered}", w.len());
            for (i, a) in w.iter().enumerate() {
                let (s, d) = (a.shape.size(), Point::new(a.at.x - 40.0, a.at.y - 10.0));
                assert!(shape.contains(d.x.abs() + s.0 / 2.0, d.y.abs() + s.1 / 2.0, -1e-9), "inside the pad");
                for c in &w[i + 1..] {
                    let gap = ((a.at.x - c.at.x).abs() - s.0).max((a.at.y - c.at.y).abs() - s.1);
                    assert!(gap > MIN_WEB - 1e-9, "a web of {gap}");
                }
            }
        }
        // all of it: one opening
        let mut b = with_heat_pad(PadShape::Rect { w: 3.2, h: 3.2 });
        b.rules.paste_cover = 100.0;
        assert_eq!(openings(&b, Side::Top).iter().filter(|o| o.pad == b.pads.len() - 1).count(), 1);
    }

    #[test]
    fn the_openings_shrink_and_small_ones_are_told() {
        let mut b = board();
        let full = openings(&b, Side::Top)[0].shape.size();
        b.rules.paste_shrink = 0.05;
        let less = openings(&b, Side::Top)[0].shape.size();
        assert!((full.0 - less.0 - 0.1).abs() < 1e-9 && (full.1 - less.1 - 0.1).abs() < 1e-9);
        b.rules.paste_shrink = 0.0;
        assert!(too_small(&b).is_empty());
        // 0.25 x 0.25 in 0.12 mm: 0.0625 / (1.0 x 0.12) = 0.52
        let o = Opening { at: Point::default(), shape: PadShape::Rect { w: 0.25, h: 0.25 }, pad: 0 };
        assert!((o.area_ratio(0.12) - 0.0625 / 0.12).abs() < 1e-9);
        let c = Opening { shape: PadShape::Circle { d: 0.4 }, ..o };
        assert!((c.area_ratio(0.1) - 1.0).abs() < 1e-9, "d / 4t of a round opening");
    }

    #[test]
    fn the_files_have_a_paste_layer_for_each_side_with_paste() {
        let mut b = with_heat_pad(PadShape::Rect { w: 3.2, h: 3.2 });
        let paste = |b: &Board| crate::export::fab_files(b).into_iter().filter(|(n, _)| n.ends_with(".GTP") || n.ends_with(".GBP")).collect::<Vec<_>>();
        let f = paste(&b);
        assert_eq!(f.iter().map(|x| x.0.as_str()).collect::<Vec<_>>(), ["demo.GTP"]);
        assert!(f[0].1.contains("%TF.FileFunction,Paste,Top*%"));
        let flashes = parse_gerber(&f[0].1).unwrap().iter().filter(|p| matches!(p, Prim::Flash { .. })).count();
        assert_eq!(flashes, openings(&b, Side::Top).len());
        b.unfitted = vec!["R1".into(), "R2".into(), "U1".into()];
        assert!(paste(&b).is_empty(), "no paste, no stencil");
    }
}
