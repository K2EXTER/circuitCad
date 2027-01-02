//! Assemble the full fabrication package (Gerber + drill, zipped).

use crate::{excellon, gerber, Board, Side};
use std::io::{Cursor, Write};
use zip::write::SimpleFileOptions;

/// (file name, contents). Names follow the KiCad/Protel convention that
/// JLCPCB, PCBWay, OSH Park etc. recognise automatically.
pub fn fab_files(board: &Board) -> Vec<(String, String)> {
    let n = &board.name;
    let mut files = vec![
        (format!("{n}.GTL"), gerber::copper(board, Side::Top)),
        (format!("{n}.GBL"), gerber::copper(board, Side::Bottom)),
        (format!("{n}.GTS"), gerber::mask(board, Side::Top)),
        (format!("{n}.GBS"), gerber::mask(board, Side::Bottom)),
        (format!("{n}.GTO"), gerber::silk(board, Side::Top)),
        (format!("{n}.GBO"), gerber::silk(board, Side::Bottom)),
        (format!("{n}.GKO"), gerber::outline(board)),
        (format!("{n}-PTH.DRL"), excellon::plated(board)),
        (format!("{n}-NPTH.DRL"), excellon::non_plated(board)),
    ];
    // the solder paste, for a stencil (only the sides that have any)
    for (ext, side) in [("GTP", Side::Top), ("GBP", Side::Bottom)] {
        if let Some(text) = gerber::paste(board, side) {
            files.push((format!("{n}.{ext}"), text));
        }
    }
    // inner copper layers: .G1, .G2 ... (the Protel convention)
    for k in 1..=board.inner_layers {
        files.insert(1 + k as usize, (format!("{n}.G{k}"), gerber::copper(board, Side::Inner(k))));
    }
    files
}

pub fn zip_bytes(board: &Board) -> zip::result::ZipResult<Vec<u8>> {
    zip_files(fab_files(board))
}

/// The files of the board's panel (`Board::panel`) and their zip's name and bytes; `None` when it has none.
#[allow(clippy::type_complexity)]
pub fn panel_package(board: &Board) -> Option<Result<(Vec<(String, String)>, String, Vec<u8>), String>> {
    let spec = board.panel.as_ref()?;
    Some(crate::panel::files(board, spec).and_then(|files| {
        let zip = zip_files(files.clone()).map_err(|e| e.to_string())?;
        Ok((files, format!("{}_panel_gerber.zip", board.name), zip))
    }))
}

pub fn zip_files(files: Vec<(String, String)>) -> zip::result::ZipResult<Vec<u8>> {
    let mut zw = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let opts = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    for (name, data) in files {
        zw.start_file(name, opts)?;
        zw.write_all(data.as_bytes())?;
    }
    Ok(zw.finish()?.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::*;

    fn sample() -> Board {
        let mut b = Board::new("demo", 30.0, 20.0);
        b.pads.push(Pad::new(Point::new(5.0, 5.0), PadShape::Circle { d: 1.6 }, Some(0.8), Side::Top));
        b.pads.push(Pad::new(Point::new(15.0, 5.0), PadShape::Rect { w: 1.0, h: 1.5 }, None, Side::Top));
        b.tracks.push(Track {
            side: Side::Top,
            a: Point::new(5.0, 5.0),
            b: Point::new(15.0, 5.0),
            width: 0.25,
        });
        b.vias.push(Via { pos: Point::new(10.0, 10.0), diameter: 0.6, drill: 0.3, net: String::new() });
        b.holes.push(Hole::new(Point::new(2.0, 2.0), 3.2));
        b
    }

    #[test]
    fn gerber_copper_contents() {
        let g = gerber::copper(&sample(), Side::Top);
        assert!(g.contains("%FSLAX46Y46*%"));
        assert!(g.contains("%MOMM*%"));
        assert!(g.contains("%ADD10C,0.250000*%"));
        assert!(g.contains("X5000000Y5000000D02*"));
        assert!(g.contains("X15000000Y5000000D01*"));
        assert!(g.contains("R,1.000000X1.500000"));
        assert!(g.ends_with("M02*\n"));
    }

    #[test]
    fn smd_pad_not_on_bottom() {
        let g = gerber::copper(&sample(), Side::Bottom);
        assert!(!g.contains("R,1.000000X1.500000"));
        assert!(g.contains("C,1.600000")); // through-hole pad
    }

    #[test]
    fn vias_are_tented() {
        let g = gerber::mask(&sample(), Side::Top);
        assert!(!g.contains("X10000000Y10000000"));
    }

    #[test]
    fn drill_files() {
        let d = excellon::plated(&sample());
        assert!(d.contains("T1C0.300"));
        assert!(d.contains("T2C0.800"));
        assert!(d.contains("X5.0000Y5.0000"));
        assert!(d.ends_with("M30\n"));
        assert!(excellon::non_plated(&sample()).contains("C3.200"));
    }

    #[test]
    fn zip_has_all_files() {
        let bytes = zip_bytes(&sample()).unwrap();
        let ar = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
        assert_eq!(ar.len(), 9);
    }

    #[test]
    fn drc_flags_problems() {
        let mut b = sample();
        assert!(drc::check(&b).is_empty());
        b.tracks.push(Track {
            side: Side::Top,
            a: Point::new(1.0, 1.0),
            b: Point::new(50.0, 1.0),
            width: 0.05,
        });
        let msgs: Vec<_> = drc::check(&b).into_iter().map(|v| v.message).collect();
        assert!(msgs.iter().any(|m| m.contains("配線の幅")));
        assert!(msgs.iter().any(|m| m.contains("基板の外")));
    }
}
