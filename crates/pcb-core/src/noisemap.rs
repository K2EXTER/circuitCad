//! The board's magnetic noise map: where the switching currents of a circuit make a magnetic field near the board, and how far it
//! reaches. The currents come from a transient run: what each part puts into each net over time (`PartCurrent`, worked out by the
//! simulator), split over the part's pads on that net. In the copper each pad's current runs along the way `irdrop::net_drop`
//! finds from the net's supply pad (a star: exact for a tree of copper), so every piece of track and every via carries the sum of
//! the currents of the pads beyond it.
//!
//! The return current: under a track, a pour on another layer (of another net: a ground or supply plane) carries the return
//! current right under it at high frequency, which seen from above is the track's mirror image in the plane with the opposite
//! current. Where the plane under the track has a gap (a slit, a cut between two pours), the return current cannot follow it: it
//! goes round the gap in the plane (the shortest way through the copper, `detour`), and the loop the current makes grows. A track
//! with no plane under it has no image: its return is wherever its net's partner copper is (a ground track, say), which is in the
//! map as that net's own current.
//!
//! The field is the Biot-Savart law for straight pieces of current (quasi-static: the board is small next to the wavelength),
//! summed with the phase of each frequency, at a height over the top (or under the bottom) face. The answer is the RMS field in a
//! band of frequencies (the strongest bins of the spectrum in it), in dBµA/m. It compares layouts (a smaller loop, a plane under it,
//! a slit) and points at the copper that makes the field; it is not the field at 3 m of an EMC test. Planes shield what is behind
//! them from the side they face. The current closes its loops through the parts, along a way half as high as their bodies (`body_pieces`);
//! a coil's leakage flux, the case and cables are not in it.

use crate::geom::inside_polygon;
use crate::model::{Board, Point, Role};
use crate::zonefill::FillShape;

/// What one part puts into one net over time (A, positive into the net), sampled every `dt` of `NoiseInput`.
#[derive(Clone, Debug)]
pub struct PartCurrent {
    pub refdes: String,
    pub net: String,
    pub i: Vec<f64>,
}

/// The currents of a stretch of a transient run, evenly sampled (the settled part: whole periods are best, any is fine).
#[derive(Clone, Debug, Default)]
pub struct NoiseInput {
    pub dt: f64,
    pub parts: Vec<PartCurrent>,
}

/// Which face the map is over, how high, and the band.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NoiseSpec {
    /// Height of the map over the face (mm): a near-field probe held over the board.
    pub height_mm: f64,
    /// Cell of the map (mm); 0 picks one (1 mm, coarser on big boards).
    pub cell_mm: f64,
    /// The band (Hz).
    pub f_lo: f64,
    pub f_hi: f64,
    /// Over the bottom face instead of the top.
    pub bottom: bool,
    /// Most frequency bins summed (the strongest in the band).
    pub max_bins: usize,
    /// The level the noise's reach is measured to (dBµA/m); `None`: 20 dB under the board's strongest field.
    pub limit_db: Option<f64>,
}

impl Default for NoiseSpec {
    fn default() -> Self {
        Self { height_mm: 3.0, cell_mm: 0.0, f_lo: 150e3, f_hi: 30e6, bottom: false, max_bins: 40, limit_db: None }
    }
}

/// A net whose current makes field: its own strongest field, where, and how far it reaches.
#[derive(Clone, Debug, PartialEq)]
pub struct NetSource {
    pub net: String,
    /// Its own field at its strongest (dBµA/m) and where.
    pub peak_db: f64,
    pub at: Point,
    /// The farthest a cell nearest the net's copper is from it where the field is at the limit or over (mm): how far it reaches.
    pub range_mm: f64,
    /// RMS current in the band on its busiest piece of copper (A).
    pub amps: f64,
    /// Length of its tracks that carry current (mm), the area of its own pour that does (mm²), and the share of it all over a plane
    /// (0 to 1).
    pub length_mm: f64,
    pub pour_mm2: f64,
    pub over_plane: f64,
    /// What would help, in words.
    pub hint: String,
}

/// A track over a gap in the plane under it: where, the gap's width along the track (mm), and the way the return current goes
/// round it in the plane (mm; `None`: no way round, the plane is cut through).
#[derive(Clone, Debug, PartialEq)]
pub struct SlitCrossing {
    pub net: String,
    pub at: Point,
    pub gap_mm: f64,
    pub detour_mm: Option<f64>,
}

/// A net that picks noise up easily (a sense, analog or feedback net) and the strongest field along its tracks.
#[derive(Clone, Debug, PartialEq)]
pub struct Victim {
    pub net: String,
    pub db: f64,
    pub at: Point,
    /// How far below the board's strongest field (dB).
    pub below_peak_db: f64,
}

/// The map: cells from (`x0`, `y0`), `d` mm square, `w` × `h`, row by row; dBµA/m, `NaN` off the board.
#[derive(Clone, Debug)]
pub struct NoiseMap {
    pub x0: f64,
    pub y0: f64,
    pub d: f64,
    pub w: usize,
    pub h: usize,
    pub db: Vec<f64>,
    pub max_db: f64,
    pub at: Point,
    /// The level the reach is measured to (dBµA/m) and the board's area at it or over (mm²).
    pub limit_db: f64,
    pub area_mm2: f64,
    /// Nets by their own strongest field, strongest first.
    pub sources: Vec<NetSource>,
    pub slits: Vec<SlitCrossing>,
    pub victims: Vec<Victim>,
    /// The frequencies summed (Hz).
    pub freqs: Vec<f64>,
}

impl NoiseMap {
    /// The field (dBµA/m) at a point, if it is on the board.
    pub fn at_point(&self, p: Point) -> Option<f64> {
        let i = ((p.x - self.x0) / self.d).floor();
        let j = ((p.y - self.y0) / self.d).floor();
        if i < 0.0 || j < 0.0 || i as usize >= self.w || j as usize >= self.h {
            return None;
        }
        Some(self.db[j as usize * self.w + i as usize]).filter(|v| v.is_finite())
    }
}

/// A straight piece of current (mm; `z` down from the top copper) and its current per frequency bin (A, complex: re, im).
#[derive(Clone, Debug)]
struct Piece {
    a: [f64; 3],
    b: [f64; 3],
    /// The nearest the field is worked out to its middle line (half its width).
    r: f64,
    net: usize,
    /// Real copper (not an image or a detour in a plane): counts for the length and the range.
    real: bool,
}

/// What a forward piece of current is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Src {
    /// A track or a hole (or a stretch of one).
    Copper,
    /// A block of a pour's current (`pour_pieces`).
    Pour,
    /// The way through a part's body from its pads (`body_pieces`).
    Body,
}

/// A current per frequency bin (A, complex: re, im).
pub(crate) type Phasors = Vec<(f64, f64)>;

/// Most cells of a map (the cell grows on big boards).
const MAX_CELLS: f64 = 8000.0;
/// Sampling of a track to find the plane under it (mm).
const STEP: f64 = 0.25;
/// Cell of the raster a detour is found on (mm).
const RASTER: f64 = 0.25;

pub fn noise_map(board: &Board, input: &NoiseInput, spec: &NoiseSpec) -> Result<NoiseMap, String> {
    let n = input.parts.iter().map(|p| p.i.len()).max().unwrap_or(0);
    if n < 16 || !(input.dt > 0.0) {
        return Err("電流の波形がありません。回路図で過渡解析を実行してから計算してください".into());
    }
    if board.outline.len() < 3 {
        return Err("基板の外形がありません".into());
    }
    // --- the spectrum of each part's current: the strongest bins in the band
    let series: Vec<&[f64]> = input.parts.iter().map(|p| p.i.as_slice()).collect();
    let (freqs, spectra) = band_spectra(&series, input.dt, spec.f_lo, spec.f_hi, spec.max_bins, "流れる電流")?;
    let nb = freqs.len();

    // --- the pads' currents per bin, then each piece of copper's
    let conn = crate::drc::connectivity(board);
    let layers = board.copper_layers();
    let nl = layers.len();
    let board_mm = crate::irdrop::BOARD_MM;
    let layer_z = |i: usize| board_mm * i as f64 / (nl.max(2) - 1) as f64;
    let layer_of_z = |z: f64| ((z / board_mm) * (nl.max(2) - 1) as f64).round().clamp(0.0, (nl - 1) as f64) as usize;
    let mut nets: Vec<String> = vec![];
    // per net: pad index -> current per bin
    let mut pad_i: Vec<std::collections::BTreeMap<(String, String), Phasors>> = vec![];
    for (p, s) in input.parts.iter().zip(&spectra) {
        // the circuit's net names are not case sensitive; the board's spelling is the one used
        let pads: Vec<&crate::model::Pad> = board.pads.iter().filter(|q| q.refdes == p.refdes && q.net.eq_ignore_ascii_case(&p.net) && !p.net.is_empty()).collect();
        let Some(net) = pads.first().map(|q| q.net.clone()) else { continue };
        let k = match nets.iter().position(|x| *x == net) {
            Some(k) => k,
            None => {
                nets.push(net);
                pad_i.push(Default::default());
                nets.len() - 1
            }
        };
        let share = 1.0 / pads.len() as f64;
        for q in pads {
            let e = pad_i[k].entry((q.refdes.clone(), q.pin.clone())).or_insert_with(|| vec![(0.0, 0.0); nb]);
            for (j, c) in s.iter().enumerate() {
                e[j].0 += c.0 * share;
                e[j].1 += c.1 * share;
            }
        }
    }
    let spec_ir = crate::irdrop::IrSpec::default();
    // --- planes: the fills of each layer by net
    let fills = crate::zonefill::merged_fills(board, &conn);
    let fills_on = |layer: usize, not_net: &str| -> Vec<&FillShape> { fills.iter().filter(|(s, n, _)| *s == layers[layer] && n != not_net).flat_map(|(_, _, f)| f.iter()).collect() };
    let covered = |shapes: &[&FillShape], p: Point| shapes.iter().any(|f| inside_polygon(&f.outer, p) && !f.holes.iter().any(|h| inside_polygon(h, p)));
    // the ground nets that are the return plane of a track of another net carrying current (a pour of theirs under or over it on
    // another layer): their current is the tracks' images, so it is not put in again as the pours' own
    let return_nets: std::collections::HashSet<&str> = fills
        .iter()
        .filter(|(side, net, shapes)| {
            let shapes: Vec<&FillShape> = shapes.iter().collect();
            crate::drc::is_ground_net(net)
                && board.tracks.iter().enumerate().any(|(ti, t)| {
                    t.side != *side
                        && conn.track_net(ti).is_some_and(|tn| tn != net && nets.iter().any(|x| x == tn))
                        && [t.a, t.b, Point::new((t.a.x + t.b.x) / 2.0, (t.a.y + t.b.y) / 2.0)].iter().any(|&p| covered(&shapes, p))
                })
        })
        .map(|(_, net, _)| net.as_str())
        .collect();
    // forward pieces (deduplicated by their ends), with the current from a to b per bin, and what they are
    let mut fwd: Vec<(crate::irdrop::PathSeg, usize, Phasors, Src)> = vec![];
    let mut pour_mm2 = vec![0.0f64; nets.len()];
    for (k, net) in nets.iter().enumerate() {
        // a net with a pour of its own that is not the return plane: its current spreads through the pour (and the tracks beside it)
        let own_pour = !return_nets.contains(net.as_str()) && board.zones.iter().any(|z| z.net == *net && z.has_area());
        if own_pour && let Some(f) = crate::irdrop::net_flow(board, &conn, net, &spec_ir) {
            pour_mm2[k] = pour_pieces(&f, &pad_i[k], k, nb, &mut fwd);
            continue;
        }
        let d = crate::irdrop::net_drop(board, &conn, net, 0.0, &spec_ir, None);
        for pd in &d.pads {
            let Some(cur) = pad_i[k].get(&(pd.refdes.clone(), pd.pin.clone())) else { continue };
            for s in &pd.path {
                // the pad's current flows from the pad towards the supply pad: from b to a along the path
                let key = |s: &crate::irdrop::PathSeg| (s.a, s.b, s.z, s.z2);
                let same = fwd.iter().position(|(f, kk, _, _)| *kk == k && key(f) == key(s));
                let rev = fwd.iter().position(|(f, kk, _, _)| *kk == k && (f.a, f.b, f.z, f.z2) == (s.b, s.a, s.z2, s.z));
                let (idx, sign) = match (same, rev) {
                    (Some(i), _) => (i, -1.0),
                    (None, Some(i)) => (i, 1.0),
                    (None, None) => {
                        fwd.push((*s, k, vec![(0.0, 0.0); nb], Src::Copper));
                        (fwd.len() - 1, -1.0)
                    }
                };
                for (j, c) in cur.iter().enumerate() {
                    fwd[idx].2[j].0 += sign * c.0;
                    fwd[idx].2[j].1 += sign * c.1;
                }
            }
        }
    }
    if fwd.is_empty() {
        return Err("電流の流れる配線が見つかりません。基板の部品とネットが回路図と同じか (回路図から取り込み)、配線がつながっているか確かめてください".into());
    }
    body_pieces(board, &pad_i, nb, &mut fwd);

    // --- a raster of each plane (for the detours), made when first asked for
    let (bx0, by0, bx1, by1) = bbox(&board.outline);
    let mut rasters: std::collections::HashMap<(usize, String), Raster> = Default::default();

    let mut pieces: Vec<Piece> = vec![];
    let mut amps: Vec<Vec<(f64, f64)>> = vec![];
    let mut slits: Vec<SlitCrossing> = vec![];
    let mut over_len = vec![0.0f64; nets.len()];
    // the length of each net's copper, and of its tracks (the pieces of a pour count for the share over a plane)
    let mut len = vec![0.0f64; nets.len()];
    let mut track_len = vec![0.0f64; nets.len()];
    let z_obs = if spec.bottom { board_mm + spec.height_mm } else { -spec.height_mm };
    let neg = |c: &Vec<(f64, f64)>| c.iter().map(|x| (-x.0, -x.1)).collect::<Vec<_>>();
    for (s, k, cur, src) in &fwd {
        let p3 = |p: Point, z: f64| [p.x, p.y, z];
        // a part's body is not copper: it makes field, but counts for no net's copper (length, range, share over a plane)
        let real = *src != Src::Body;
        let copper = if real { 1.0 } else { 0.0 };
        let r = (s.width / 2.0).max(0.05);
        let flat = s.a.dist(s.b) > 1e-9 && (s.z - s.z2).abs() < 1e-9;
        if !flat {
            // a via (or a step between layers)
            pieces.push(Piece { a: p3(s.a, s.z), b: p3(s.b, s.z2), r, net: *k, real });
            amps.push(cur.clone());
            continue;
        }
        let l_track = layer_of_z(s.z);
        let seg_len = s.a.dist(s.b);
        len[*k] += copper * seg_len;
        if *src == Src::Copper {
            track_len[*k] += seg_len;
        }
        // the nearest other layer with copper of another net under some of the track
        let m = ((seg_len / STEP).ceil() as usize).max(2);
        let pt = |t: f64| Point::new(s.a.x + (s.b.x - s.a.x) * t, s.a.y + (s.b.y - s.a.y) * t);
        let mut best: Option<(usize, Vec<bool>)> = None;
        for l in (0..nl).filter(|&l| l != l_track) {
            let shapes = fills_on(l, &nets[*k]);
            if shapes.is_empty() {
                continue;
            }
            let cov: Vec<bool> = (0..m).map(|q| covered(&shapes, pt((q as f64 + 0.5) / m as f64))).collect();
            if cov.iter().any(|c| *c) && best.as_ref().is_none_or(|(bl, _)| (layer_z(l) - s.z).abs() < (layer_z(*bl) - s.z).abs()) {
                best = Some((l, cov));
            }
        }
        let Some((lp, cov)) = best else {
            pieces.push(Piece { a: p3(s.a, s.z), b: p3(s.b, s.z), r, net: *k, real });
            amps.push(cur.clone());
            continue;
        };
        let pz = layer_z(lp);
        let zi = 2.0 * pz - s.z;
        // the plane between the track and the face looked at shields it where it is whole
        let shielded = if spec.bottom { pz > s.z } else { pz < s.z };
        // runs of covered and uncovered samples
        let mut runs: Vec<(bool, usize, usize)> = vec![];
        for (q, c) in cov.iter().enumerate() {
            match runs.last_mut() {
                Some(r) if r.0 == *c => r.2 = q + 1,
                _ => runs.push((*c, q, q + 1)),
            }
        }
        let tt = |q: usize| q as f64 / m as f64;
        for (ri, &(c, q0, q1)) in runs.iter().enumerate() {
            let (pa, pb) = (pt(tt(q0)), pt(tt(q1)));
            if c {
                over_len[*k] += copper * pa.dist(pb);
                if !shielded {
                    pieces.push(Piece { a: p3(pa, s.z), b: p3(pb, s.z), r, net: *k, real });
                    amps.push(cur.clone());
                    pieces.push(Piece { a: p3(pa, zi), b: p3(pb, zi), r, net: *k, real: false });
                    amps.push(neg(cur));
                }
                continue;
            }
            pieces.push(Piece { a: p3(pa, s.z), b: p3(pb, s.z), r, net: *k, real });
            amps.push(cur.clone());
            // a gap with plane on both sides: the return goes round it in the plane, from the far side back to the near one (only
            // for tracks: not for the small pieces a pour's current is cut into, nor a part's body)
            if *src != Src::Copper || ri == 0 || ri + 1 == runs.len() {
                continue;
            }
            let gap = pa.dist(pb);
            let key = (lp, nets[*k].clone());
            if !rasters.contains_key(&key) {
                rasters.insert(key.clone(), Raster::new(&fills_on(lp, &nets[*k]), (bx0, by0, bx1, by1)));
            }
            let way = rasters[&key].way(pb, pa);
            let mid = Point::new((pa.x + pb.x) / 2.0, (pa.y + pb.y) / 2.0);
            slits.push(SlitCrossing { net: nets[*k].clone(), at: mid, gap_mm: gap, detour_mm: way.as_ref().map(|w| w.windows(2).map(|x| x[0].dist(x[1])).sum::<f64>()) });
            if let Some(w) = way {
                // the image ends at the gap's edges: down (or up) to the plane, round in it from the far edge to the near one
                // (against the track's current: the same current on pieces laid the other way), and back
                let cut = cur.clone();
                pieces.push(Piece { a: p3(pb, zi), b: p3(pb, pz), r, net: *k, real: false });
                amps.push(cut.clone());
                for x in w.windows(2) {
                    pieces.push(Piece { a: p3(x[0], pz), b: p3(x[1], pz), r: RASTER, net: *k, real: false });
                    amps.push(cut.clone());
                }
                pieces.push(Piece { a: p3(pa, pz), b: p3(pa, zi), r, net: *k, real: false });
                amps.push(cut);
            }
        }
    }

    // --- the map: each net's field on its own (its peak and reach), all of them summed with their phases
    let area = polygon_area(&board.outline).abs().max(1.0);
    let d = if spec.cell_mm > 0.0 { spec.cell_mm } else { 1.0f64.max((area / MAX_CELLS).sqrt()) };
    let (w, h) = ((((bx1 - bx0) / d).ceil() as usize).max(1), (((by1 - by0) / d).ceil() as usize).max(1));
    let cells: Vec<Option<Point>> = (0..w * h)
        .map(|c| {
            let p = Point::new(bx0 + (c % w) as f64 * d + d / 2.0, by0 + (c / w) as f64 * d + d / 2.0);
            inside_polygon(&board.outline, p).then_some(p)
        })
        .collect();
    let rows: Vec<usize> = (0..h).collect();
    // per cell: |H|² summed over the bins, from the complex sum of all the pieces per bin
    let per_row: Vec<Vec<f64>> = crate::par::par_map(&rows, |&j| {
        (0..w)
            .map(|i| {
                let Some(p) = cells[j * w + i] else { return f64::NAN };
                let o = [p.x, p.y, z_obs];
                let mut all = vec![[(0.0f64, 0.0f64); 3]; nb];
                for (pc, cur) in pieces.iter().zip(&amps) {
                    let g = biot_savart(pc, o);
                    for (b, c) in cur.iter().enumerate() {
                        for ax in 0..3 {
                            all[b][ax].0 += g[ax] * c.0;
                            all[b][ax].1 += g[ax] * c.1;
                        }
                    }
                }
                all.iter().flat_map(|v| v.iter()).map(|c| c.0 * c.0 + c.1 * c.1).sum()
            })
            .collect()
    });
    let to_db = |h2: f64| 20.0 * ((h2.sqrt() * 1000.0) / 1e-6).max(1e-3).log10();
    let mut db = vec![f64::NAN; w * h];
    let (mut max_db, mut at) = (f64::NEG_INFINITY, Point::new(bx0, by0));
    for (j, row) in per_row.iter().enumerate() {
        for (i, tot) in row.iter().enumerate() {
            if tot.is_finite() {
                let v = to_db(*tot);
                db[j * w + i] = v;
                if v > max_db {
                    max_db = v;
                    at = cells[j * w + i].unwrap();
                }
            }
        }
    }
    // each net: the cells nearest its copper (of all the copper carrying current) are its own; its peak is the strongest of them,
    // its reach the farthest of them from its copper with the field at the limit or over
    let real: Vec<&Piece> = pieces.iter().filter(|p| p.real).collect();
    let owner: Vec<Option<(usize, f64)>> = cells
        .iter()
        .map(|c| {
            let p = (*c)?;
            real.iter().map(|pc| (pc.net, dist_2d(p, pc))).min_by(|a, b| a.1.total_cmp(&b.1))
        })
        .collect();
    let limit = spec.limit_db.unwrap_or(max_db - 20.0);
    let area_mm2 = db.iter().filter(|v| **v >= limit).count() as f64 * d * d;
    let mut sources = vec![];
    for (k, net) in nets.iter().enumerate() {
        let mine: Vec<usize> = (0..w * h).filter(|&c| owner[c].is_some_and(|o| o.0 == k) && db[c].is_finite()).collect();
        let Some(&top_c) = mine.iter().max_by(|&&a, &&b| db[a].total_cmp(&db[b])) else { continue };
        let peak = (db[top_c], cells[top_c].unwrap());
        let range = mine.iter().filter(|&&c| db[c] >= limit).map(|&c| owner[c].unwrap().1).fold(0.0, f64::max);
        let busiest = fwd.iter().filter(|f| f.1 == k && f.3 != Src::Body).map(|f| f.2.iter().map(|c| c.0 * c.0 + c.1 * c.1).sum::<f64>().sqrt()).fold(0.0, f64::max);
        let over = if len[k] > 0.0 { over_len[k] / len[k] } else { 0.0 };
        let crossings = slits.iter().filter(|s| s.net == *net).count();
        let hint = if crossings > 0 {
            format!("スリット (ベタの切れ目) の上を {crossings} か所で渡っています。戻りの電流が切れ目を回り道して、電流の輪が大きくなります。配線を切れ目を避けて引くか、切れ目をなくすか、渡る所にコンデンサ (つなぎ) を置きます")
        } else if over < 0.5 && len[k] > 0.0 {
            let what = if track_len[k] > 0.0 { "配線" } else { "このネットのベタ" };
            format!("{what}の {:.0}% しかほかのネットのベタ (基準面) の上を通っていません。隣の層に GND のベタを敷くと、戻りの電流が配線の真下を流れ、磁界が小さくなります", over * 100.0)
        } else {
            "電流の輪を小さくします: 入力のコンデンサ・スイッチ・ダイオードを寄せて、配線を短く太く、行きと帰りを重ねます".to_string()
        };
        sources.push(NetSource { net: net.clone(), peak_db: peak.0, at: peak.1, range_mm: range, amps: busiest, length_mm: track_len[k], pour_mm2: pour_mm2[k], over_plane: over, hint });
    }
    // the nets that make field: copper of their own carrying a real share of the current (a net that is all pour is the return)
    let top_amps = sources.iter().map(|s| s.amps).fold(0.0, f64::max);
    sources.retain(|s| (s.length_mm > 0.0 || s.pour_mm2 > 0.0) && s.amps >= 0.02 * top_amps);
    sources.sort_by(|a, b| b.peak_db.total_cmp(&a.peak_db));
    // nets that pick noise up: sense / analog classes, and feedback / reference names
    let mut victims = vec![];
    let quiet = |net: &str| quiet_net(board, net);
    let cell_db = |p: Point| -> Option<f64> {
        let (i, j) = (((p.x - bx0) / d).floor(), ((p.y - by0) / d).floor());
        (i >= 0.0 && j >= 0.0 && (i as usize) < w && (j as usize) < h).then(|| db[j as usize * w + i as usize]).filter(|v| v.is_finite())
    };
    for (ti, t) in board.tracks.iter().enumerate() {
        let Some(net) = conn.track_net(ti) else { continue };
        if !quiet(net) {
            continue;
        }
        let m = ((t.a.dist(t.b) / d).ceil() as usize).max(1);
        for q in 0..=m {
            let f = q as f64 / m as f64;
            let p = Point::new(t.a.x + (t.b.x - t.a.x) * f, t.a.y + (t.b.y - t.a.y) * f);
            let Some(v) = cell_db(p) else { continue };
            match victims.iter_mut().find(|x: &&mut Victim| x.net == net) {
                Some(x) if x.db >= v => {}
                Some(x) => {
                    x.db = v;
                    x.at = p;
                }
                None => victims.push(Victim { net: net.to_string(), db: v, at: p, below_peak_db: 0.0 }),
            }
        }
    }
    for v in victims.iter_mut() {
        v.below_peak_db = max_db - v.db;
    }
    victims.sort_by(|a, b| b.db.total_cmp(&a.db));
    Ok(NoiseMap { x0: bx0, y0: by0, d, w, h, db, max_db, at, limit_db: limit, area_mm2, sources, slits, victims, freqs })
}

/// The way the current goes through each part from its pads (the pads' currents `pad_i`, per net index): from each pad straight up
/// to half the body's height (`model3d::part_body_height`; down for a part on the bottom), then across to the middle of its pads
/// there. A two-pad part is a bridge over the board as high as half its body; a part with more pads, a star. A pad's current goes
/// into its net, so inside the part it runs from the middle to the pad. Without this the loops of the current end at the pads: a
/// tall electrolytic or a standing TO-220 closes its loop high over the board, which makes the loop bigger.
fn body_pieces(board: &Board, pad_i: &[std::collections::BTreeMap<(String, String), Phasors>], nb: usize, fwd: &mut Vec<(crate::irdrop::PathSeg, usize, Phasors, Src)>) {
    let board_mm = crate::irdrop::BOARD_MM;
    // per part: its pads with a current (net index, position, current)
    let mut by_part: std::collections::BTreeMap<&str, Vec<(usize, Point, &Phasors)>> = Default::default();
    for (k, pads) in pad_i.iter().enumerate() {
        for ((refdes, pin), cur) in pads {
            if let Some(p) = board.pads.iter().find(|p| p.refdes == *refdes && p.pin == *pin) {
                by_part.entry(refdes.as_str()).or_default().push((k, p.pos, cur));
            }
        }
    }
    for (refdes, pads) in by_part {
        if pads.len() < 2 {
            continue;
        }
        let part = board.parts.iter().find(|p| p.refdes == refdes);
        let h = part.map_or(0.0, |p| crate::model3d::part_body_height(board, p)).max(0.0);
        let bottom = part.is_some_and(|p| p.side == crate::model::Side::Bottom);
        let (z_pad, z_body) = if bottom { (board_mm, board_mm + h / 2.0) } else { (0.0, -h / 2.0) };
        let n = pads.len() as f64;
        let mid = Point::new(pads.iter().map(|p| p.1.x).sum::<f64>() / n, pads.iter().map(|p| p.1.y).sum::<f64>() / n);
        // the width of the way, which is also the nearest the field is worked out to it: a probe cannot go into the body, so a tall
        // part's way is not looked at nearer than about half its height (a standing TO-220 stands through a map 3 mm high)
        let width = h.max(0.5);
        let seg = |a: Point, b: Point, z: f64, z2: f64| crate::irdrop::PathSeg { a, b, z, z2, width, plane: None };
        for (k, at, cur) in pads {
            let cur = cur.clone();
            debug_assert_eq!(cur.len(), nb);
            if at.dist(mid) > 1e-9 {
                fwd.push((seg(mid, at, z_body, z_body), k, cur.clone(), Src::Body));
            }
            if h > 0.0 {
                fwd.push((seg(at, at, z_body, z_pad), k, cur, Src::Body));
            }
        }
    }
}

/// Most blocks a net's pour current is summed into (the block grows past 1 mm on big pours).
const MAX_POUR_BLOCKS: f64 = 1500.0;

/// The pieces of a net whose current spreads through a pour (`flow`, per 1 A at each pad; `pad_i` the pads' currents per bin): its
/// tracks and holes as they are, and the links of the pour's grid summed into square blocks (about 1 mm), each one piece across x
/// and one across y with the block's current × length: the field of the many small links is that of their sum a few blocks away.
/// Returns the area of the blocks (mm²).
fn pour_pieces(
    flow: &crate::irdrop::NetFlow,
    pad_i: &std::collections::BTreeMap<(String, String), Phasors>,
    k: usize,
    nb: usize,
    fwd: &mut Vec<(crate::irdrop::PathSeg, usize, Phasors, Src)>,
) -> f64 {
    use crate::irdrop::FlowKind;
    // the current of each edge per bin: the pads' currents times their flows
    let mut cur = vec![vec![(0.0f64, 0.0f64); nb]; flow.edges.len()];
    for (who, u) in &flow.pads {
        let Some(c) = pad_i.get(who) else { continue };
        for (e, &ue) in u.iter().enumerate() {
            if ue.abs() < 1e-9 {
                continue;
            }
            for (j, cj) in c.iter().enumerate() {
                cur[e][j].0 += cj.0 * ue;
                cur[e][j].1 += cj.1 * ue;
            }
        }
    }
    let size = |c: &Phasors| c.iter().map(|x| x.0 * x.0 + x.1 * x.1).sum::<f64>().sqrt();
    let top = cur.iter().map(size).fold(0.0, f64::max);
    if !(top > 0.0) {
        return 0.0;
    }
    let pour: Vec<usize> = (0..flow.edges.len()).filter(|&e| flow.edges[e].1 == FlowKind::Pour).collect();
    for (e, (s, kind)) in flow.edges.iter().enumerate() {
        if *kind != FlowKind::Pour && size(&cur[e]) > 1e-6 * top {
            fwd.push((*s, k, cur[e].clone(), Src::Copper));
        }
    }
    // the blocks: grown when the pour is big
    let mid = |e: usize| {
        let s = &flow.edges[e].0;
        Point::new((s.a.x + s.b.x) / 2.0, (s.a.y + s.b.y) / 2.0)
    };
    let key = |e: usize, blk: f64| {
        let p = mid(e);
        ((flow.edges[e].0.z * 1000.0).round() as i64, (p.x / blk).floor() as i64, (p.y / blk).floor() as i64)
    };
    let count = pour.iter().map(|&e| key(e, 1.0)).collect::<std::collections::HashSet<_>>().len() as f64;
    let blk = (count / MAX_POUR_BLOCKS).sqrt().max(1.0);
    // per block: the sum of the links' midpoints and their number, and the current × length across x and y per bin
    type Block = (Point, usize, Phasors, Phasors);
    let mut blocks: std::collections::BTreeMap<(i64, i64, i64), Block> = Default::default();
    for &e in &pour {
        let s = &flow.edges[e].0;
        let (dx, dy) = (s.b.x - s.a.x, s.b.y - s.a.y);
        let b = blocks.entry(key(e, blk)).or_insert_with(|| (Point::new(0.0, 0.0), 0, vec![(0.0, 0.0); nb], vec![(0.0, 0.0); nb]));
        let m = mid(e);
        b.0 = Point::new(b.0.x + m.x, b.0.y + m.y);
        b.1 += 1;
        for (j, c) in cur[e].iter().enumerate() {
            b.2[j].0 += c.0 * dx;
            b.2[j].1 += c.1 * dx;
            b.3[j].0 += c.0 * dy;
            b.3[j].1 += c.1 * dy;
        }
    }
    let area = blocks.len() as f64 * blk * blk;
    for ((zk, _, _), (sum, n, mx, my)) in blocks {
        let c = Point::new(sum.x / n as f64, sum.y / n as f64);
        let z = zk as f64 / 1000.0;
        for (m, (ux, uy)) in [(mx, (1.0, 0.0)), (my, (0.0, 1.0))] {
            let amps: Phasors = m.iter().map(|x| (x.0 / blk, x.1 / blk)).collect();
            if size(&amps) <= 1e-6 * top {
                continue;
            }
            let (a, b) = (Point::new(c.x - ux * blk / 2.0, c.y - uy * blk / 2.0), Point::new(c.x + ux * blk / 2.0, c.y + uy * blk / 2.0));
            fwd.push((crate::irdrop::PathSeg { a, b, z, z2: z, width: blk, plane: None }, k, amps, Src::Pour));
        }
    }
    area
}

/// A net that picks noise up easily: of a sense or analog class, or named as a feedback, sense, reference or ADC input (FB, SENSE, REF,
/// AIN, ADC in the name).
pub(crate) fn quiet_net(board: &Board, net: &str) -> bool {
    let u = net.to_ascii_uppercase();
    board.net_classes.iter().any(|c| matches!(c.role, Role::Sense | Role::Analog) && c.nets.iter().any(|n| n == net)) || ["FB", "SENSE", "REF", "AIN", "ADC"].iter().any(|w| u.contains(w))
}

/// The spectrum of each series (sampled every `dt`, its mean taken off, a Hann window) at the bins of the band that are strongest over
/// all of them together (at most `max_bins`): the frequencies, and per series an RMS phasor per bin. `what` names the quantity in the
/// message when the band has nothing ("流れる電流").
pub(crate) fn band_spectra(series: &[&[f64]], dt: f64, f_lo: f64, f_hi: f64, max_bins: usize, what: &str) -> Result<(Vec<f64>, Vec<Phasors>), String> {
    let n = series.iter().map(|s| s.len()).max().unwrap_or(0);
    let nfft = n.next_power_of_two().max(2);
    let df = 1.0 / (nfft as f64 * dt);
    let k_lo = ((f_lo / df).ceil() as usize).max(1);
    let k_hi = ((f_hi / df).floor() as usize).min(nfft / 2 - 1);
    if k_lo > k_hi {
        return Err(format!("この帯 ({f_lo} 〜 {f_hi} Hz) には、過渡解析の長さと刻みで決まる周波数の点がありません (間隔 {df:.3e} Hz・上限 {:.3e} Hz)。過渡解析を長く (低い帯) か、刻みを細かく (高い帯) してください", 0.5 / dt));
    }
    let full: Vec<Phasors> = series
        .iter()
        .map(|x| {
            let len = x.len();
            let mean = x.iter().sum::<f64>() / len.max(1) as f64;
            let mut re: Vec<f64> = vec![0.0; nfft];
            let mut im = vec![0.0; nfft];
            for (k, v) in x.iter().enumerate() {
                let w = 0.5 - 0.5 * (2.0 * std::f64::consts::PI * k as f64 / (len.max(2) - 1) as f64).cos();
                re[k] = (v - mean) * w;
            }
            fft(&mut re, &mut im);
            // one-sided peak amplitude (Hann: coherent gain 1/2), as an RMS phasor (÷√2), the power spread of the window (ENBW 1.5)
            let scale = 4.0 / len.max(1) as f64 / std::f64::consts::SQRT_2 / 1.5f64.sqrt();
            (k_lo..=k_hi).map(|k| (re[k] * scale, im[k] * scale)).collect()
        })
        .collect();
    let mut power: Vec<(usize, f64)> = (0..=k_hi - k_lo).map(|b| (b, full.iter().map(|s| s[b].0 * s[b].0 + s[b].1 * s[b].1).sum::<f64>())).collect();
    power.sort_by(|a, b| b.1.total_cmp(&a.1));
    let top = power.first().map_or(0.0, |p| p.1);
    if !(top > 0.0) {
        return Err(format!("この帯に、{what}の変化がありません (直流だけか、帯の外)"));
    }
    let bins: Vec<usize> = power.iter().take(max_bins.max(1)).filter(|p| p.1 > 1e-8 * top).map(|p| p.0).collect();
    let freqs = bins.iter().map(|b| (k_lo + b) as f64 * df).collect();
    let picked = full.iter().map(|s| bins.iter().map(|&b| s[b]).collect()).collect();
    Ok((freqs, picked))
}

/// The field (A/mm per A) of a straight piece of current at `o`: Biot-Savart for a finite line, kept finite inside the copper.
fn biot_savart(p: &Piece, o: [f64; 3]) -> [f64; 3] {
    let u = [p.b[0] - p.a[0], p.b[1] - p.a[1], p.b[2] - p.a[2]];
    let l = (u[0] * u[0] + u[1] * u[1] + u[2] * u[2]).sqrt();
    if l < 1e-9 {
        return [0.0; 3];
    }
    let u = [u[0] / l, u[1] / l, u[2] / l];
    let r1 = [o[0] - p.a[0], o[1] - p.a[1], o[2] - p.a[2]];
    let r2 = [o[0] - p.b[0], o[1] - p.b[1], o[2] - p.b[2]];
    let along = r1[0] * u[0] + r1[1] * u[1] + r1[2] * u[2];
    let rho = [r1[0] - along * u[0], r1[1] - along * u[1], r1[2] - along * u[2]];
    let rl = (rho[0] * rho[0] + rho[1] * rho[1] + rho[2] * rho[2]).sqrt().max(p.r);
    let n1 = (r1[0] * r1[0] + r1[1] * r1[1] + r1[2] * r1[2]).sqrt().max(p.r);
    let n2 = (r2[0] * r2[0] + r2[1] * r2[1] + r2[2] * r2[2]).sqrt().max(p.r);
    let c1 = along / n1;
    let c2 = (r2[0] * u[0] + r2[1] * u[1] + r2[2] * u[2]) / n2;
    let mag = (c1 - c2) / (4.0 * std::f64::consts::PI * rl);
    // direction u × ρ̂ (ρ̂ undefined on the line: no field there)
    let rr = (rho[0] * rho[0] + rho[1] * rho[1] + rho[2] * rho[2]).sqrt();
    if rr < 1e-12 {
        return [0.0; 3];
    }
    let rh = [rho[0] / rr, rho[1] / rr, rho[2] / rr];
    let dir = [u[1] * rh[2] - u[2] * rh[1], u[2] * rh[0] - u[0] * rh[2], u[0] * rh[1] - u[1] * rh[0]];
    [dir[0] * mag, dir[1] * mag, dir[2] * mag]
}

/// Distance on the board (mm) from a point to a piece's ends and line.
fn dist_2d(p: Point, pc: &Piece) -> f64 {
    let (a, b) = (Point::new(pc.a[0], pc.a[1]), Point::new(pc.b[0], pc.b[1]));
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let l2 = dx * dx + dy * dy;
    let t = if l2 < 1e-18 { 0.0 } else { (((p.x - a.x) * dx + (p.y - a.y) * dy) / l2).clamp(0.0, 1.0) };
    p.dist(Point::new(a.x + dx * t, a.y + dy * t))
}

fn bbox(poly: &[Point]) -> (f64, f64, f64, f64) {
    poly.iter().fold((f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY), |(a, b, c, d), p| (a.min(p.x), b.min(p.y), c.max(p.x), d.max(p.y)))
}

fn polygon_area(poly: &[Point]) -> f64 {
    let n = poly.len();
    (0..n).map(|i| poly[i].x * poly[(i + 1) % n].y - poly[(i + 1) % n].x * poly[i].y).sum::<f64>() / 2.0
}

/// A plane's copper on a fine grid, to find the way a return current takes round a gap.
struct Raster {
    x0: f64,
    y0: f64,
    w: usize,
    h: usize,
    copper: Vec<bool>,
}

impl Raster {
    fn new(shapes: &[&FillShape], (x0, y0, x1, y1): (f64, f64, f64, f64)) -> Self {
        let (w, h) = ((((x1 - x0) / RASTER).ceil() as usize).max(1), (((y1 - y0) / RASTER).ceil() as usize).max(1));
        let mut copper = vec![false; w * h];
        for (c, v) in copper.iter_mut().enumerate() {
            let p = Point::new(x0 + ((c % w) as f64 + 0.5) * RASTER, y0 + ((c / w) as f64 + 0.5) * RASTER);
            *v = shapes.iter().any(|f| inside_polygon(&f.outer, p) && !f.holes.iter().any(|hh| inside_polygon(hh, p)));
        }
        Self { x0, y0, w, h, copper }
    }

    fn cell(&self, p: Point) -> Option<usize> {
        let (i, j) = (((p.x - self.x0) / RASTER).floor(), ((p.y - self.y0) / RASTER).floor());
        (i >= 0.0 && j >= 0.0 && (i as usize) < self.w && (j as usize) < self.h).then(|| j as usize * self.w + i as usize)
    }

    fn centre(&self, c: usize) -> Point {
        Point::new(self.x0 + ((c % self.w) as f64 + 0.5) * RASTER, self.y0 + ((c / self.w) as f64 + 0.5) * RASTER)
    }

    /// The shortest way through the copper from `a` to `b` (both on copper, or next to it), as corners; `None` when none.
    fn way(&self, a: Point, b: Point) -> Option<Vec<Point>> {
        let near = |p: Point| -> Option<usize> {
            let c = self.cell(p)?;
            if self.copper[c] {
                return Some(c);
            }
            // the nearest copper cell within 1 mm
            let r = (1.0 / RASTER) as i64;
            let (ci, cj) = ((c % self.w) as i64, (c / self.w) as i64);
            let mut best: Option<(i64, usize)> = None;
            for dj in -r..=r {
                for di in -r..=r {
                    let (i, j) = (ci + di, cj + dj);
                    if i < 0 || j < 0 || i >= self.w as i64 || j >= self.h as i64 {
                        continue;
                    }
                    let k = j as usize * self.w + i as usize;
                    if self.copper[k] && best.is_none_or(|b| di * di + dj * dj < b.0) {
                        best = Some((di * di + dj * dj, k));
                    }
                }
            }
            best.map(|b| b.1)
        };
        let (s, t) = (near(a)?, near(b)?);
        // A* with 8 neighbours
        let n = self.w * self.h;
        let mut g = vec![f64::INFINITY; n];
        let mut prev = vec![usize::MAX; n];
        let goal = self.centre(t);
        let hcost = |c: usize| self.centre(c).dist(goal);
        let mut open = std::collections::BinaryHeap::new();
        g[s] = 0.0;
        open.push(Node(hcost(s), s));
        while let Some(Node(_, u)) = open.pop() {
            if u == t {
                break;
            }
            let (ui, uj) = ((u % self.w) as i64, (u / self.w) as i64);
            for (di, dj) in [(1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (1, -1), (-1, 1), (-1, -1)] {
                let (i, j) = (ui + di, uj + dj);
                if i < 0 || j < 0 || i >= self.w as i64 || j >= self.h as i64 {
                    continue;
                }
                let v = j as usize * self.w + i as usize;
                if !self.copper[v] {
                    continue;
                }
                let step = if di != 0 && dj != 0 { std::f64::consts::SQRT_2 } else { 1.0 } * RASTER;
                if g[u] + step < g[v] {
                    g[v] = g[u] + step;
                    prev[v] = u;
                    open.push(Node(g[v] + hcost(v), v));
                }
            }
        }
        if !g[t].is_finite() {
            return None;
        }
        let mut cells = vec![t];
        while *cells.last().unwrap() != s {
            cells.push(prev[*cells.last().unwrap()]);
        }
        cells.reverse();
        // keep the corners: drop cells in line with their neighbours
        let mut pts: Vec<Point> = vec![a];
        for k in 1..cells.len().saturating_sub(1) {
            let (p, c, q) = (cells[k - 1], cells[k], cells[k + 1]);
            if (c as i64 - p as i64) != (q as i64 - c as i64) {
                pts.push(self.centre(c));
            }
        }
        pts.push(b);
        Some(pts)
    }
}

/// A* queue entry: smallest cost first.
struct Node(f64, usize);
impl PartialEq for Node {
    fn eq(&self, o: &Self) -> bool {
        self.0 == o.0
    }
}
impl Eq for Node {}
impl PartialOrd for Node {
    fn partial_cmp(&self, o: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(o))
    }
}
impl Ord for Node {
    fn cmp(&self, o: &Self) -> std::cmp::Ordering {
        o.0.total_cmp(&self.0)
    }
}

/// In-place radix-2 FFT (the length a power of two).
pub(crate) fn fft(re: &mut [f64], im: &mut [f64]) {
    let n = re.len();
    let mut j = 0;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j |= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        let ang = -2.0 * std::f64::consts::PI / len as f64;
        let (wr, wi) = (ang.cos(), ang.sin());
        for start in (0..n).step_by(len) {
            let (mut cr, mut ci) = (1.0, 0.0);
            for k in 0..len / 2 {
                let (a, b) = (start + k, start + k + len / 2);
                let (tr, ti) = (re[b] * cr - im[b] * ci, re[b] * ci + im[b] * cr);
                re[b] = re[a] - tr;
                im[b] = im[a] - ti;
                re[a] += tr;
                im[a] += ti;
                let nr = cr * wr - ci * wi;
                ci = cr * wi + ci * wr;
                cr = nr;
            }
        }
        len <<= 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Pad, PadShape, Part, Side, Track, Zone};

    #[test]
    fn a_long_straight_wire_gives_i_over_two_pi_r() {
        let pc = Piece { a: [-1000.0, 0.0, 0.0], b: [1000.0, 0.0, 0.0], r: 0.1, net: 0, real: true };
        let g = biot_savart(&pc, [0.0, 0.0, -5.0]);
        let mag = (g[0] * g[0] + g[1] * g[1] + g[2] * g[2]).sqrt();
        let want = 1.0 / (2.0 * std::f64::consts::PI * 5.0);
        assert!((mag - want).abs() / want < 1e-3, "{mag} {want}");
        // around the wire, across it
        assert!(g[0].abs() < 1e-12 && g[1].abs() > 0.99 * mag, "{g:?}");
    }

    /// A loop: net A along y = 10 from V1 to R1, net B back along y = 10 + `gap`; 1 A at 1 MHz. Optionally a plane on the bottom,
    /// with a slit across under the A track (from the bottom edge up to y = 14, 1 mm wide at x = 30).
    fn loop_board(gap: f64, plane: bool, slit: bool) -> (Board, NoiseInput) {
        let mut b = Board::new("loop", 60.0, 40.0);
        let pad = |r: &str, pin: &str, net: &str, x: f64, y: f64| {
            let mut p = Pad::new(Point::new(x, y), PadShape::Rect { w: 1.0, h: 1.0 }, None, Side::Top);
            p.refdes = r.into();
            p.pin = pin.into();
            p.net = net.into();
            p
        };
        let y2 = 10.0 + gap;
        b.pads.extend([pad("V1", "1", "A", 10.0, 10.0), pad("R1", "1", "A", 50.0, 10.0), pad("R1", "2", "B", 50.0, y2), pad("V1", "2", "B", 10.0, y2)]);
        b.tracks.push(Track { side: Side::Top, a: Point::new(10.0, 10.0), b: Point::new(50.0, 10.0), width: 0.5 });
        b.tracks.push(Track { side: Side::Top, a: Point::new(50.0, y2), b: Point::new(10.0, y2), width: 0.5 });
        if plane {
            let rect = |x0: f64, y0: f64, x1: f64, y1: f64| vec![Point::new(x0, y0), Point::new(x1, y0), Point::new(x1, y1), Point::new(x0, y1)];
            if slit {
                // one pour with a notch from the bottom edge up to y = 14, 1 mm wide at x = 30: a slit under the A track
                let p = |x: f64, y: f64| Point::new(x, y);
                b.zones.push(Zone::new("", Side::Bottom, vec![p(0.5, 0.5), p(29.5, 0.5), p(29.5, 20.0), p(30.5, 20.0), p(30.5, 0.5), p(59.5, 0.5), p(59.5, 39.5), p(0.5, 39.5)]));
            } else {
                b.zones.push(Zone::new("", Side::Bottom, rect(0.5, 0.5, 59.5, 39.5)));
            }
        }
        let dt = 1e-8;
        let n = 1024;
        let wave: Vec<f64> = (0..n).map(|k| (2.0 * std::f64::consts::PI * 1e6 * k as f64 * dt).sin()).collect();
        let neg: Vec<f64> = wave.iter().map(|v| -v).collect();
        let parts = vec![
            PartCurrent { refdes: "V1".into(), net: "A".into(), i: wave.clone() },
            PartCurrent { refdes: "R1".into(), net: "A".into(), i: neg.clone() },
            PartCurrent { refdes: "R1".into(), net: "B".into(), i: wave },
            PartCurrent { refdes: "V1".into(), net: "B".into(), i: neg },
        ];
        (b, NoiseInput { dt, parts })
    }

    fn spec() -> NoiseSpec {
        NoiseSpec { f_lo: 0.5e6, f_hi: 2e6, cell_mm: 1.0, ..Default::default() }
    }

    #[test]
    fn a_smaller_loop_and_a_plane_under_it_make_less_field() {
        let (b, i) = loop_board(20.0, false, false);
        let big = noise_map(&b, &i, &spec()).unwrap();
        let (b, i) = loop_board(2.0, false, false);
        let small = noise_map(&b, &i, &spec()).unwrap();
        let (b, i) = loop_board(20.0, true, false);
        let planed = noise_map(&b, &i, &spec()).unwrap();
        // a 1 MHz sine of 1 A peak: about 1 / (2π · 3 mm) · 1000 / √2 = 37.5 A/m right over a track, 151 dBµA/m
        assert!((140.0..160.0).contains(&big.max_db), "{}", big.max_db);
        assert!(small.max_db < big.max_db - 1.0, "close tracks: {} against {}", small.max_db, big.max_db);
        // away from the copper the small loop dies off much faster
        let far = Point::new(30.0, 35.0);
        assert!(small.at_point(far).unwrap() < big.at_point(far).unwrap() - 10.0);
        assert!(planed.at_point(far).unwrap() < big.at_point(far).unwrap() - 5.0, "the plane under it: {:?} {:?}", planed.at_point(far), big.at_point(far));
        assert_eq!(big.sources.len(), 2);
        assert!(big.sources[0].range_mm > small.sources[0].range_mm, "{} {}", big.sources[0].range_mm, small.sources[0].range_mm);
        assert!(planed.sources.iter().all(|s| s.over_plane > 0.9), "{:?}", planed.sources);
    }

    /// Net A made of a strip of pour (3 mm wide) in place of its track: its current is in the map as the track's was, a little weaker
    /// right over it (spread over the strip), and A is in the table with the strip's length.
    #[test]
    fn a_net_that_is_a_strip_of_pour_makes_field_like_its_track() {
        let (b, i) = loop_board(20.0, false, false);
        let track = noise_map(&b, &i, &spec()).unwrap();
        let (mut b, i) = loop_board(20.0, false, false);
        b.tracks.remove(0);
        let p = |x: f64, y: f64| Point::new(x, y);
        b.zones.push(Zone::new("A", Side::Top, vec![p(9.0, 8.5), p(51.0, 8.5), p(51.0, 11.5), p(9.0, 11.5)]));
        let pour = noise_map(&b, &i, &spec()).unwrap();
        let a = pour.sources.iter().find(|s| s.net == "A").expect("A in the table");
        assert!(a.length_mm == 0.0 && a.pour_mm2 > 100.0, "{a:?}");
        let over = Point::new(30.0, 10.0);
        let (t, q) = (track.at_point(over).unwrap(), pour.at_point(over).unwrap());
        assert!(q < t + 0.5 && q > t - 4.0, "over the strip: pour {q} against track {t}");
        // away from it the same loop gives the same field
        let far = Point::new(30.0, 35.0);
        let (t, q) = (track.at_point(far).unwrap(), pour.at_point(far).unwrap());
        assert!((q - t).abs() < 1.0, "far: pour {q} against track {t}");
    }

    /// The loop closes through the parts: a tall electrolytic (C1 standing on the board) in place of a chip capacitor raises its part
    /// of the loop over the board, which adds an upright loop of its leads and body, and the field beside it grows; far from it the
    /// loop is nearly the same.
    #[test]
    fn a_tall_part_closes_its_loop_high_over_the_board() {
        let map = |fp: &str| {
            let (mut b, mut i) = loop_board(5.0, false, false);
            for p in b.pads.iter_mut().filter(|p| p.refdes == "R1") {
                p.refdes = "C1".into();
            }
            for x in i.parts.iter_mut().filter(|p| p.refdes == "R1") {
                x.refdes = "C1".into();
            }
            b.parts.push(Part { refdes: "C1".into(), value: "100u".into(), footprint: fp.into(), pos: Point::new(50.0, 12.5), rot: 0, side: Side::Top });
            assert!(crate::model3d::part_body_height(&b, &b.parts[0]) > if fp.contains("Radial") { 4.0 } else { 0.0 });
            noise_map(&b, &i, &spec()).unwrap()
        };
        let (chip, tall) = (map("C_0805_2012Metric"), map("CP_Radial_D10.0mm_P5.00mm"));
        // beside it (just off the can, 10 mm across), on the axis of the upright loop its leads and body make (4.5 mm high, its way at
        // 2.25 mm: 5 × 2.25 mm against the 40 × 5 mm of the tracks): about 2 dB more (3 dB at 3 mm, 1 dB at 9 mm)
        let beside = Point::new(56.0, 12.5);
        let (c, t) = (chip.at_point(beside).unwrap(), tall.at_point(beside).unwrap());
        assert!(t > c + 1.0, "beside the capacitor: tall {t} against chip {c}");
        let far = Point::new(20.0, 35.0);
        let (c, t) = (chip.at_point(far).unwrap(), tall.at_point(far).unwrap());
        assert!((t - c).abs() < 2.0, "far: tall {t} against chip {c}");
        // the body is not copper: the nets keep their own length
        assert_eq!(tall.sources.iter().find(|s| s.net == "A").unwrap().length_mm, chip.sources.iter().find(|s| s.net == "A").unwrap().length_mm);
    }

    #[test]
    fn a_track_over_a_slit_makes_the_return_go_round_and_more_field() {
        let (b, i) = loop_board(20.0, true, false);
        let whole = noise_map(&b, &i, &spec()).unwrap();
        let (b, i) = loop_board(20.0, true, true);
        let cut = noise_map(&b, &i, &spec()).unwrap();
        assert!(whole.slits.is_empty());
        assert_eq!(cut.slits.len(), 1, "{:?}", cut.slits);
        let s = &cut.slits[0];
        assert_eq!(s.net, "A");
        assert!((s.gap_mm - 1.0).abs() < 0.6, "{s:?}");
        // round the end of the slit at y = 20 and back: about 2 × 10 mm more than the gap
        let detour = s.detour_mm.unwrap();
        assert!(detour > 18.0 && detour < 26.0, "{s:?}");
        let over = Point::new(30.0, 16.0);
        assert!(cut.at_point(over).unwrap() > whole.at_point(over).unwrap() + 3.0, "{:?} {:?}", cut.at_point(over), whole.at_point(over));
        assert!(cut.sources.iter().any(|x| x.net == "A" && x.hint.contains("スリット")));
    }
}
