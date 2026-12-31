//! The board's electric noise map: where the copper whose voltage swings fast (a switching node, a drain on a tab) makes an electric
//! field near the board, how far it reaches, and how much of it couples into the nets that pick noise up easily (feedback, sense,
//! analog inputs) as a capacitance and a noise current.
//!
//! The voltages come from a transient run: each net's voltage over time (`NetVoltage`), its spectrum in the band (the strongest bins,
//! as `noisemap::band_spectra`). The copper (pads, tracks, the pours as filled) is cut into small patches; the charges on them for a set
//! of voltages follow from the potential coefficients (free space: P_ij = 1 / (4πε0 r_ij), the centre of a uniformly charged rectangle
//! on the diagonal), solved once (Cholesky) for each net at 1 V with every other copper at 0 V. So a ground pour or plane at 0 V takes
//! the field lines (it shields), a slit in it lets them through, and the charge a net at 1 V puts on a quiet net is their mutual
//! capacitance. The field over the board is the Coulomb field of the charges, each net's scaled by its voltage per bin and summed
//! with the phase, in dBµV/m. The ground of the circuit is taken as the far surroundings (0 V at infinity). The board's FR-4 (εr 4.5)
//! is in the coefficients as a permittivity between each two patches (`er_between`): 4.5 straight across the board, 2.75 (half air) side
//! by side on a face; so a plane under a pad holds its field as it does on a real board.

use crate::geom::inside_polygon;
use crate::model::{Board, PadShape, Point, Side};
use crate::noisemap::{band_spectra, NoiseSpec, Phasors};

/// One net's voltage over time (V), sampled every `dt` of `EInput`.
#[derive(Clone, Debug)]
pub struct NetVoltage {
    pub net: String,
    pub v: Vec<f64>,
}

#[derive(Clone, Debug, Default)]
pub struct EInput {
    pub dt: f64,
    pub nets: Vec<NetVoltage>,
}

/// A net whose voltage swing makes field.
#[derive(Clone, Debug, PartialEq)]
pub struct ESource {
    pub net: String,
    pub peak_db: f64,
    pub at: Point,
    /// How far from its copper the field stays at the limit or over (mm).
    pub range_mm: f64,
    /// RMS voltage in the band (V).
    pub volts: f64,
    /// Its copper's area (mm², every layer).
    pub copper_mm2: f64,
    pub hint: String,
}

/// A swinging net coupling into a quiet one: the capacitance between them (pF, with the board's εr), the noise current it drives
/// into the quiet net in the band (A RMS), and where on the quiet net most of it lands.
#[derive(Clone, Debug, PartialEq)]
pub struct ECoupling {
    pub from: String,
    pub to: String,
    pub pf: f64,
    pub amps: f64,
    pub at: Point,
    pub hint: String,
}

#[derive(Clone, Debug)]
pub struct EFieldMap {
    pub x0: f64,
    pub y0: f64,
    pub d: f64,
    pub w: usize,
    pub h: usize,
    /// dBµV/m, `NaN` off the board.
    pub db: Vec<f64>,
    pub max_db: f64,
    pub at: Point,
    pub limit_db: f64,
    pub area_mm2: f64,
    pub sources: Vec<ESource>,
    pub couplings: Vec<ECoupling>,
    pub freqs: Vec<f64>,
    /// Patches the copper was cut into, and their size (mm).
    pub patches: usize,
    pub patch_mm: f64,
}

impl EFieldMap {
    pub fn at_point(&self, p: Point) -> Option<f64> {
        let (i, j) = (((p.x - self.x0) / self.d).floor(), ((p.y - self.y0) / self.d).floor());
        if i < 0.0 || j < 0.0 || i as usize >= self.w || j as usize >= self.h {
            return None;
        }
        Some(self.db[j as usize * self.w + i as usize]).filter(|v| v.is_finite())
    }
}

/// A patch of copper: its centre (mm; z down from the top copper), half sides (mm) and net.
#[derive(Clone, Copy, Debug)]
struct Patch {
    c: [f64; 3],
    hx: f64,
    hy: f64,
    net: usize,
}

/// About this many patches at most (the patch grows on big boards): the solve is n³/6.
const MAX_PATCHES: f64 = 1400.0;
const EPS0: f64 = 8.854e-12;
/// FR-4's εr, and what copper on a face sees: half air, half board.
const ER_BOARD: f64 = 4.5;
const ER_FACE: f64 = (1.0 + ER_BOARD) / 2.0;

/// The permittivity (relative) between two patches: across the board (different layers, close together) the field runs in FR-4;
/// side by side on a layer, or far apart, half in the air.
fn er_between(a: &Patch, b: &Patch) -> f64 {
    let dz = (a.c[2] - b.c[2]).abs();
    if dz < 1e-9 {
        return ER_FACE;
    }
    let dxy = ((a.c[0] - b.c[0]).powi(2) + (a.c[1] - b.c[1]).powi(2)).sqrt();
    let t = (dxy / (2.0 * dz)).min(1.0);
    ER_BOARD * (1.0 - t) + ER_FACE * t
}

pub fn efield_map(board: &Board, input: &EInput, spec: &NoiseSpec) -> Result<EFieldMap, String> {
    if input.nets.iter().all(|n| n.v.len() < 16) || !(input.dt > 0.0) {
        return Err("電圧の波形がありません。回路図で過渡解析を実行してから計算してください".into());
    }
    if board.outline.len() < 3 {
        return Err("基板の外形がありません".into());
    }
    let series: Vec<&[f64]> = input.nets.iter().map(|n| n.v.as_slice()).collect();
    let (freqs, spectra) = band_spectra(&series, input.dt, spec.f_lo, spec.f_hi, spec.max_bins, "電圧")?;
    let nb = freqs.len();

    // --- the copper, net by net, cut into patches
    let conn = crate::drc::connectivity(board);
    let layers = board.copper_layers();
    let nl = layers.len();
    let board_mm = crate::irdrop::BOARD_MM;
    let layer_z = |side: Side| layers.iter().position(|&s| s == side).map(|i| board_mm * i as f64 / (nl.max(2) - 1) as f64);
    let fills = crate::zonefill::merged_fills(board, &conn);
    let fill_area: f64 = fills.iter().flat_map(|(_, _, f)| f.iter()).map(|f| polygon_area(&f.outer).abs() - f.holes.iter().map(|h| polygon_area(h).abs()).sum::<f64>()).sum();
    let pad_area: f64 = board.pads.iter().map(|p| p.shape.size().0 * p.shape.size().1).sum();
    let track_area: f64 = board.tracks.iter().map(|t| t.a.dist(t.b) * t.width).sum();
    let s = 0.5f64.max(((fill_area + pad_area + track_area) / MAX_PATCHES).sqrt());
    let mut nets: Vec<String> = vec![];
    let mut net_of = |name: &str| -> usize {
        match nets.iter().position(|n| n == name) {
            Some(k) => k,
            None => {
                nets.push(name.to_string());
                nets.len() - 1
            }
        }
    };
    let mut patches: Vec<Patch> = vec![];
    for p in board.pads.iter().filter(|p| !p.net.is_empty()) {
        let net = net_of(&p.net);
        let (w, h) = p.shape.size();
        let (nx, ny) = (((w / s).ceil() as usize).max(1), ((h / s).ceil() as usize).max(1));
        let sides: Vec<Side> = if p.drill.is_some() { layers.clone() } else { vec![p.side] };
        for side in sides {
            let Some(z) = layer_z(side) else { continue };
            for i in 0..nx {
                for j in 0..ny {
                    let (dx, dy) = (-w / 2.0 + (i as f64 + 0.5) * w / nx as f64, -h / 2.0 + (j as f64 + 0.5) * h / ny as f64);
                    if matches!(p.shape, PadShape::Poly(_)) && nx * ny > 1 && !p.shape.contains(dx, dy, 0.0) {
                        continue;
                    }
                    if let PadShape::Circle { d } = p.shape
                        && nx * ny > 1
                        && dx * dx + dy * dy > d * d / 4.0
                    {
                        continue;
                    }
                    patches.push(Patch { c: [p.pos.x + dx, p.pos.y + dy, z], hx: w / nx as f64 / 2.0, hy: h / ny as f64 / 2.0, net });
                }
            }
        }
    }
    for (ti, t) in board.tracks.iter().enumerate() {
        let Some(name) = conn.track_net(ti) else { continue };
        let Some(z) = layer_z(t.side) else { continue };
        let net = net_of(name);
        let len = t.a.dist(t.b);
        let m = ((len / s).ceil() as usize).max(1);
        for k in 0..m {
            let f = (k as f64 + 0.5) / m as f64;
            patches.push(Patch { c: [t.a.x + (t.b.x - t.a.x) * f, t.a.y + (t.b.y - t.a.y) * f, z], hx: (len / m as f64 / 2.0).max(t.width / 2.0), hy: t.width / 2.0, net });
        }
    }
    for (side, name, shapes) in &fills {
        let Some(z) = layer_z(*side) else { continue };
        let net = net_of(if name.is_empty() { "" } else { name });
        for f in shapes {
            let (x0, y0, x1, y1) = bbox(&f.outer);
            let (nx, ny) = (((x1 - x0) / s).ceil() as usize, ((y1 - y0) / s).ceil() as usize);
            for i in 0..nx {
                for j in 0..ny {
                    let c = Point::new(x0 + (i as f64 + 0.5) * s, y0 + (j as f64 + 0.5) * s);
                    if inside_polygon(&f.outer, c) && !f.holes.iter().any(|h| inside_polygon(h, c)) {
                        patches.push(Patch { c: [c.x, c.y, z], hx: s / 2.0, hy: s / 2.0, net });
                    }
                }
            }
        }
    }
    let n = patches.len();
    if n == 0 {
        return Err("基板に銅がありません".into());
    }
    if n > 4000 {
        return Err(format!("銅を {n} 個に分けることになり、多すぎて計算できません"));
    }

    // --- each net's spectrum (case does not matter in the circuit's names); ground and nets the run has not are 0 V
    let volts: Vec<Option<Phasors>> = nets
        .iter()
        .map(|name| {
            if name.eq_ignore_ascii_case("GND") || name.is_empty() {
                return None;
            }
            input.nets.iter().position(|v| v.net.eq_ignore_ascii_case(name)).map(|k| spectra[k].clone())
        })
        .collect();
    let rms = |p: &Phasors| p.iter().map(|c| c.0 * c.0 + c.1 * c.1).sum::<f64>().sqrt();
    let top_v = volts.iter().flatten().map(rms).fold(0.0, f64::max);
    if !(top_v > 0.0) {
        return Err("基板のネットに、帯の中で電圧の変わるものがありません (回路図と基板のネットの名前が同じか確かめてください)".into());
    }
    // the swinging nets: at least 1 % of the largest swing
    let driven: Vec<usize> = (0..nets.len()).filter(|&k| volts[k].as_ref().is_some_and(|v| rms(v) >= 0.01 * top_v)).collect();

    // --- potential coefficients (SI), Cholesky, the charges of each swinging net at 1 V
    let mm = 1e-3;
    let k4 = 1.0 / (4.0 * std::f64::consts::PI * EPS0);
    let rows: Vec<usize> = (0..n).collect();
    let pm: Vec<Vec<f64>> = crate::par::par_map(&rows, |&i| {
        let a = &patches[i];
        (0..=i)
            .map(|j| {
                if i == j {
                    let (p, q) = (a.hx * mm, a.hy * mm);
                    k4 * 4.0 * (p * (q / p).asinh() + q * (p / q).asinh()) / (4.0 * p * q) / ER_FACE
                } else {
                    let b = &patches[j];
                    let r = ((a.c[0] - b.c[0]).powi(2) + (a.c[1] - b.c[1]).powi(2) + (a.c[2] - b.c[2]).powi(2)).sqrt();
                    let near = 0.5 * ((a.hx * a.hy).sqrt() + (b.hx * b.hy).sqrt());
                    k4 / (r.max(near) * mm * er_between(a, b))
                }
            })
            .collect()
    });
    let l = cholesky(pm).ok_or("銅の電荷を解けませんでした (銅の形が重なりすぎています)")?;
    let unit: Vec<Vec<f64>> = crate::par::par_map(&driven, |&k| {
        let rhs: Vec<f64> = patches.iter().map(|p| if p.net == k { 1.0 } else { 0.0 }).collect();
        solve(&l, rhs)
    });

    // --- the map: per cell, the field of each swinging net at 1 V (3 axes), then summed per bin with the voltages
    let (bx0, by0, bx1, by1) = bbox(&board.outline);
    let area = polygon_area(&board.outline).abs().max(1.0);
    let d = if spec.cell_mm > 0.0 { spec.cell_mm } else { 1.0f64.max((area / 8000.0).sqrt()) };
    let (w, h) = ((((bx1 - bx0) / d).ceil() as usize).max(1), (((by1 - by0) / d).ceil() as usize).max(1));
    let cells: Vec<Option<Point>> = (0..w * h)
        .map(|c| {
            let p = Point::new(bx0 + (c % w) as f64 * d + d / 2.0, by0 + (c / w) as f64 * d + d / 2.0);
            inside_polygon(&board.outline, p).then_some(p)
        })
        .collect();
    let z_obs = if spec.bottom { board_mm + spec.height_mm } else { -spec.height_mm };
    let rows: Vec<usize> = (0..h).collect();
    let per_row: Vec<Vec<f64>> = crate::par::par_map(&rows, |&j| {
        (0..w)
            .map(|i| {
                let Some(p) = cells[j * w + i] else { return f64::NAN };
                // the field of each swinging net at 1 V
                let e1: Vec<[f64; 3]> = unit
                    .iter()
                    .map(|q| {
                        let mut e = [0.0; 3];
                        for (pc, qi) in patches.iter().zip(q) {
                            let r = [(p.x - pc.c[0]) * mm, (p.y - pc.c[1]) * mm, (z_obs - pc.c[2]) * mm];
                            let r2 = (r[0] * r[0] + r[1] * r[1] + r[2] * r[2]).max((pc.hx * pc.hy * mm * mm).max(1e-12));
                            // the charges were worked out with the board's permittivity: the field over the board is that of the
                            // potentials, so the charge counts as much as it did (÷ the face's εr)
                            let f = k4 * qi / (r2 * r2.sqrt() * ER_FACE);
                            for ax in 0..3 {
                                e[ax] += f * r[ax];
                            }
                        }
                        e
                    })
                    .collect();
                let mut s2 = 0.0;
                for b in 0..nb {
                    let mut acc = [(0.0f64, 0.0f64); 3];
                    for (e, &k) in e1.iter().zip(&driven) {
                        let v = volts[k].as_ref().unwrap()[b];
                        for (a, x) in acc.iter_mut().zip(e) {
                            a.0 += x * v.0;
                            a.1 += x * v.1;
                        }
                    }
                    s2 += acc.iter().map(|a| a.0 * a.0 + a.1 * a.1).sum::<f64>();
                }
                s2
            })
            .collect()
    });
    let to_db = |e2: f64| 20.0 * (e2.sqrt() / 1e-6).max(1e-3).log10();
    let mut db = vec![f64::NAN; w * h];
    let (mut max_db, mut at) = (f64::NEG_INFINITY, Point::new(bx0, by0));
    for (j, row) in per_row.iter().enumerate() {
        for (i, e2) in row.iter().enumerate() {
            if e2.is_finite() {
                let v = to_db(*e2);
                db[j * w + i] = v;
                if v > max_db {
                    (max_db, at) = (v, cells[j * w + i].unwrap());
                }
            }
        }
    }
    let limit = spec.limit_db.unwrap_or(max_db - 20.0);
    let area_mm2 = db.iter().filter(|v| **v >= limit).count() as f64 * d * d;

    // --- each swinging net: the cells nearest its copper (of the swinging nets'), its peak there and its reach
    let owner: Vec<Option<(usize, f64)>> = cells
        .iter()
        .map(|c| {
            let p = (*c)?;
            patches.iter().filter(|pc| driven.contains(&pc.net)).map(|pc| (pc.net, Point::new(pc.c[0], pc.c[1]).dist(p))).min_by(|a, b| a.1.total_cmp(&b.1))
        })
        .collect();
    let mut sources = vec![];
    for &k in &driven {
        let mine: Vec<usize> = (0..w * h).filter(|&c| owner[c].is_some_and(|o| o.0 == k) && db[c].is_finite()).collect();
        let Some(&top) = mine.iter().max_by(|&&a, &&b| db[a].total_cmp(&db[b])) else { continue };
        let range = mine.iter().filter(|&&c| db[c] >= limit).map(|&c| owner[c].unwrap().1).fold(0.0, f64::max);
        let copper: f64 = patches.iter().filter(|p| p.net == k).map(|p| 4.0 * p.hx * p.hy).sum();
        let v = rms(volts[k].as_ref().unwrap());
        let hint = format!("電圧が速く変わる銅が {copper:.0} mm² あります。熱に要る分だけの広さにし、雑音を拾いやすい線・コネクタ・ケーブルから離します。間に GND の銅を置くと電界を止められます");
        sources.push(ESource { net: nets[k].clone(), peak_db: db[top], at: cells[top].unwrap(), range_mm: range, volts: v, copper_mm2: copper, hint });
    }
    sources.sort_by(|a, b| b.peak_db.total_cmp(&a.peak_db));

    // --- the couplings into the quiet nets: the charge a swinging net at 1 V puts on them is minus their capacitance
    let mut couplings = vec![];
    for (u, &k) in driven.iter().enumerate() {
        let v = volts[k].as_ref().unwrap();
        for (q, name) in nets.iter().enumerate() {
            if q == k || !crate::noisemap::quiet_net(board, name) {
                continue;
            }
            let on: Vec<usize> = (0..n).filter(|&i| patches[i].net == q).collect();
            let c = -on.iter().map(|&i| unit[u][i]).sum::<f64>();
            if !(c > 1e-16) {
                continue;
            }
            let amps = freqs.iter().zip(v).map(|(f, x)| (2.0 * std::f64::consts::PI * f * c).powi(2) * (x.0 * x.0 + x.1 * x.1)).sum::<f64>().sqrt();
            let most = on.iter().copied().min_by(|&a, &b| unit[u][a].total_cmp(&unit[u][b])).unwrap();
            let hint = format!(
                "{} の電圧の変化が {:.2} pF で {} に入り、帯の雑音電流は {}A。インピーダンス 10 kΩ のネットなら {}V。間に GND の銅 (ガード) を通すか、離すか、{} の銅を小さくします",
                nets[k],
                c * 1e12,
                name,
                eng(amps),
                eng(amps * 1e4),
                nets[k]
            );
            couplings.push(ECoupling { from: nets[k].clone(), to: name.clone(), pf: c * 1e12, amps, at: Point::new(patches[most].c[0], patches[most].c[1]), hint });
        }
    }
    couplings.sort_by(|a, b| b.amps.total_cmp(&a.amps));
    Ok(EFieldMap { x0: bx0, y0: by0, d, w, h, db, max_db, at, limit_db: limit, area_mm2, sources, couplings, freqs, patches: n, patch_mm: s })
}

/// A number with an SI prefix (1.2 m, 340 µ).
fn eng(v: f64) -> String {
    let a = v.abs();
    let (s, p) = if a >= 1.0 {
        (v, "")
    } else if a >= 1e-3 {
        (v * 1e3, "m")
    } else if a >= 1e-6 {
        (v * 1e6, "µ")
    } else {
        (v * 1e9, "n")
    };
    format!("{s:.2} {p}")
}

/// Lower triangle (row i holds columns 0..=i) of a symmetric positive definite matrix → its Cholesky factor, in place. Blocked: each
/// block of columns is factored, then the rows below take its update in parallel (the solve is n³/6 and n is up to a few thousand).
fn cholesky(mut a: Vec<Vec<f64>>) -> Option<Vec<Vec<f64>>> {
    const B: usize = 48;
    let n = a.len();
    let threads = std::thread::available_parallelism().map_or(4, |t| t.get()).clamp(1, 16);
    let mut kb = 0;
    while kb < n {
        let ke = (kb + B).min(n);
        // the diagonal block
        for i in kb..ke {
            for j in kb..=i {
                let s: f64 = (kb..j).map(|t| a[i][t] * a[j][t]).sum();
                let v = a[i][j] - s;
                if i == j {
                    if !(v > 0.0) {
                        return None;
                    }
                    a[i][i] = v.sqrt();
                } else {
                    a[i][j] = v / a[j][j];
                }
            }
        }
        if ke < n {
            let diag: Vec<Vec<f64>> = (kb..ke).map(|j| a[j][kb..=j].to_vec()).collect();
            let (_, below) = a.split_at_mut(ke);
            let chunk = below.len().div_ceil(threads);
            // the rows below: their part in this block of columns, then the update of the rest of the row
            std::thread::scope(|sc| {
                let mut handles = vec![];
                for rows in below.chunks_mut(chunk) {
                    let diag = &diag;
                    handles.push(sc.spawn(move || {
                        for r in rows.iter_mut() {
                            for j in kb..ke {
                                let dj = &diag[j - kb];
                                let s: f64 = (kb..j).map(|t| r[t] * dj[t - kb]).sum();
                                r[j] = (r[j] - s) / dj[j - kb];
                            }
                        }
                    }));
                }
                for h in handles {
                    h.join().expect("a thread of the solve");
                }
            });
            let panel: Vec<Vec<f64>> = (ke..n).map(|i| a[i][kb..ke].to_vec()).collect();
            let (_, below) = a.split_at_mut(ke);
            std::thread::scope(|sc| {
                let mut start = 0;
                for rows in below.chunks_mut(chunk) {
                    let panel = &panel;
                    let first = start;
                    start += rows.len();
                    sc.spawn(move || {
                        for (o, r) in rows.iter_mut().enumerate() {
                            let pi = &panel[first + o];
                            for (jj, pj) in panel[..=first + o].iter().enumerate() {
                                let s: f64 = pi.iter().zip(pj).map(|(x, y)| x * y).sum();
                                r[ke + jj] -= s;
                            }
                        }
                    });
                }
            });
        }
        kb = ke;
    }
    Some(a)
}

/// Solves L Lᵀ x = b.
fn solve(l: &[Vec<f64>], mut b: Vec<f64>) -> Vec<f64> {
    let n = l.len();
    for i in 0..n {
        let s: f64 = l[i][..i].iter().zip(&b[..i]).map(|(x, y)| x * y).sum();
        b[i] = (b[i] - s) / l[i][i];
    }
    for i in (0..n).rev() {
        let mut s = b[i];
        for k in i + 1..n {
            s -= l[k][i] * b[k];
        }
        b[i] = s / l[i][i];
    }
    b
}

fn bbox(poly: &[Point]) -> (f64, f64, f64, f64) {
    poly.iter().fold((f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY), |(a, b, c, d), p| (a.min(p.x), b.min(p.y), c.max(p.x), d.max(p.y)))
}

fn polygon_area(poly: &[Point]) -> f64 {
    let n = poly.len();
    (0..n).map(|i| poly[i].x * poly[(i + 1) % n].y - poly[(i + 1) % n].x * poly[i].y).sum::<f64>() / 2.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Pad, Track, Zone};

    #[test]
    fn the_blocked_factor_solves_like_the_matrix() {
        // a 150 × 150 symmetric positive definite matrix (more than three blocks): A x = b back again
        let n = 150;
        let full: Vec<Vec<f64>> = (0..n).map(|i| (0..n).map(|j| if i == j { n as f64 } else { 1.0 / (1.0 + (i as f64 - j as f64).abs()) }).collect()).collect();
        let l = cholesky(full.iter().enumerate().map(|(i, r)| r[..=i].to_vec()).collect()).unwrap();
        let b: Vec<f64> = (0..n).map(|i| (i as f64 * 0.37).sin()).collect();
        let x = solve(&l, b.clone());
        for i in 0..n {
            let ax: f64 = (0..n).map(|j| full[i][j] * x[j]).sum();
            assert!((ax - b[i]).abs() < 1e-9, "{i}: {ax} {}", b[i]);
        }
    }

    #[test]
    fn a_square_plate_has_the_textbook_capacitance() {
        // a lone 10 mm square: C = 4πε0 · 0.367 a (Maxwell's figure for a thin square) ≈ 0.408 pF; cut into 1 mm patches
        let mut ps = vec![];
        for i in 0..10 {
            for j in 0..10 {
                ps.push(Patch { c: [i as f64 + 0.5, j as f64 + 0.5, 0.0], hx: 0.5, hy: 0.5, net: 0 });
            }
        }
        let k4 = 1.0 / (4.0 * std::f64::consts::PI * EPS0);
        let pm: Vec<Vec<f64>> = (0..ps.len())
            .map(|i| {
                (0..=i)
                    .map(|j| {
                        if i == j {
                            let p = 0.5e-3;
                            k4 * 4.0 * (2.0 * p * 1f64.asinh()) / (4.0 * p * p)
                        } else {
                            let r = ((ps[i].c[0] - ps[j].c[0]).powi(2) + (ps[i].c[1] - ps[j].c[1]).powi(2)).sqrt();
                            k4 / (r * 1e-3)
                        }
                    })
                    .collect()
            })
            .collect();
        let l = cholesky(pm).unwrap();
        let q = solve(&l, vec![1.0; 100]);
        let c: f64 = q.iter().sum();
        let want = 4.0 * std::f64::consts::PI * EPS0 * 0.367 * 10e-3;
        assert!((c - want).abs() / want < 0.05, "{c:e} {want:e}");
    }

    /// A switching net SW: a 10 × 10 mm pad at (15, 15), 10 V square wave at 200 kHz; a quiet track FB 1 mm beside it or 10 mm away;
    /// optionally a GND track between them, and a GND pour on the bottom.
    fn board(gap: f64, guard: bool, plane: bool) -> (Board, EInput) {
        let mut b = Board::new("e", 50.0, 30.0);
        let mut p = Pad::new(Point::new(15.0, 15.0), PadShape::Rect { w: 10.0, h: 10.0 }, None, Side::Top);
        p.net = "SW".into();
        p.refdes = "U1".into();
        p.pin = "1".into();
        b.pads.push(p);
        let x = 20.0 + gap;
        for (net, xx) in [("FB", x)] {
            let mut a = Pad::new(Point::new(xx, 8.0), PadShape::Rect { w: 0.6, h: 0.6 }, None, Side::Top);
            a.net = net.into();
            a.refdes = "R1".into();
            a.pin = "1".into();
            let mut c = a.clone();
            c.pos = Point::new(xx, 22.0);
            c.refdes = "R2".into();
            b.pads.extend([a, c]);
            b.tracks.push(Track { side: Side::Top, a: Point::new(xx, 8.0), b: Point::new(xx, 22.0), width: 0.25 });
        }
        if guard {
            let gx = 20.0 + gap / 2.0;
            for (r, y) in [("C1", 6.0), ("C2", 24.0)] {
                let mut g = Pad::new(Point::new(gx, y), PadShape::Rect { w: 0.6, h: 0.6 }, None, Side::Top);
                g.net = "GND".into();
                g.refdes = r.into();
                g.pin = "2".into();
                b.pads.push(g);
            }
            b.tracks.push(Track { side: Side::Top, a: Point::new(gx, 6.0), b: Point::new(gx, 24.0), width: 0.5 });
        }
        if plane {
            b.zones.push(Zone::new("", Side::Bottom, vec![Point::new(0.5, 0.5), Point::new(49.5, 0.5), Point::new(49.5, 29.5), Point::new(0.5, 29.5)]));
        }
        let dt = 1e-8;
        let v: Vec<f64> = (0..2048).map(|k| if (k / 250) % 2 == 0 { 10.0 } else { 0.0 }).collect();
        (b, EInput { dt, nets: vec![NetVoltage { net: "SW".into(), v }, NetVoltage { net: "FB".into(), v: vec![1.0; 2048] }] })
    }

    fn spec() -> NoiseSpec {
        NoiseSpec { f_lo: 100e3, f_hi: 30e6, cell_mm: 1.0, ..Default::default() }
    }

    #[test]
    fn a_guard_or_distance_cuts_the_coupling_and_a_plane_the_field() {
        let near = efield_map(&board(1.0, false, false).0, &board(1.0, false, false).1, &spec()).unwrap();
        let far = efield_map(&board(10.0, false, false).0, &board(10.0, false, false).1, &spec()).unwrap();
        let (b, i) = board(2.0, true, false);
        let guarded = efield_map(&b, &i, &spec()).unwrap();
        let (b, i) = board(2.0, false, false);
        let open = efield_map(&b, &i, &spec()).unwrap();
        let (b, i) = board(10.0, false, true);
        let planed = efield_map(&b, &i, &spec()).unwrap();
        let c = |m: &EFieldMap| m.couplings.iter().find(|c| c.from == "SW" && c.to == "FB").map_or(0.0, |c| c.pf);
        // 14 mm of track 1 mm from the edge of a 10 mm pad: a few tenths of a pF
        assert!(c(&near) > 0.05 && c(&near) < 2.0, "{:?}", near.couplings);
        assert!(c(&far) < 0.5 * c(&near), "{} {}", c(&far), c(&near));
        assert!(c(&guarded) < 0.6 * c(&open), "the GND track between them: {} against {}", c(&guarded), c(&open));
        assert_eq!(near.sources[0].net, "SW");
        assert!((near.sources[0].copper_mm2 - 100.0).abs() < 1.0, "{:?}", near.sources[0]);
        // the plane under the pad pulls the field lines down into the board: weaker away from it (right over it, about the same)
        let away = Point::new(45.0, 15.0);
        assert!(planed.at_point(away).unwrap() < far.at_point(away).unwrap() - 4.0, "{:?} {:?}", planed.at_point(away), far.at_point(away));
        // over the pad: 10 V of square wave 3 mm above, some V/m to a few hundred
        assert!((100.0..180.0).contains(&near.max_db), "{}", near.max_db);
    }
}
