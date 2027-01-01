//! The temperature map checked against another program: the same board, copper, heat and air solved as a solid by Elmer FEM
//! (<https://www.elmerfem.org>, (L)GPL, called as a program and not part of this one), as ngspice checks the circuit simulator.
//!
//! `ELMER=<folder with bin/ElmerSolver> cargo test -p pcb-core --lib elmer -- --ignored --nocapture` prints the table that is in
//! `docs/code-notes/pcb-core/thermal-check.md`.
//!
//! What is handed over, so that only the conduction in the board is compared: the copper share of every cell, the via barrels, the heat
//! that our solution puts into every cell under the parts' pads, and the air's coefficient of every cell of the two faces as ours settled.
//! The mesh is our own grid as bricks (each copper layer one brick thick, each insulation `nz` bricks or cut where our planes lie), so no
//! mesh program is needed.

use super::*;
use std::collections::BTreeMap;
use std::fmt::Write;
use std::path::{Path, PathBuf};

/// Our map and what Elmer made of it.
struct Check {
    ours: ThermalMap,
    /// Per layer and cell, °C (NaN off the board): the mean over the copper brick.
    elmer: Vec<Vec<f64>>,
    bricks: usize,
    /// The heat that goes in and the heat that Elmer's temperatures give to the air (W): equal when it is solved.
    heat: f64,
    lost: f64,
    /// Per source: the mean of Elmer's temperatures under its pads.
    pads: Vec<f64>,
}

/// The sources of the lookups Elmer calls: a value per element, read from a file once.
const LOOKUP: &str = r#"
FUNCTION Pick(Model, k, name) RESULT(v)
  USE Types
  IMPLICIT NONE
  TYPE(Model_t) :: Model
  INTEGER :: k, n, i
  CHARACTER(LEN=*) :: name
  REAL(KIND=dp) :: v
  REAL(KIND=dp), ALLOCATABLE, SAVE :: a(:)
  IF (.NOT. ALLOCATED(a)) THEN
    OPEN(77, FILE='values.dat', STATUS='OLD')
    READ(77,*) n
    ALLOCATE(a(n))
    DO i = 1, n
      READ(77,*) a(i)
    END DO
    CLOSE(77)
  END IF
  v = a(k)
END FUNCTION Pick

FUNCTION Value(Model, n, t) RESULT(v)
  USE DefUtils
  IMPLICIT NONE
  TYPE(Model_t) :: Model
  INTEGER :: n
  REAL(KIND=dp) :: t, v
  INTERFACE
    FUNCTION Pick(Model, k, name) RESULT(v)
      USE Types
      TYPE(Model_t) :: Model
      INTEGER :: k
      CHARACTER(LEN=*) :: name
      REAL(KIND=dp) :: v
    END FUNCTION Pick
  END INTERFACE
  v = Pick(Model, Model % CurrentElement % ElementIndex, 'values')
END FUNCTION Value
"#;

fn run(exe: &Path, args: &[&str], dir: &Path) -> String {
    let home = PathBuf::from(std::env::var("ELMER").unwrap());
    let mut path = vec![home.join("bin"), home.join("lib"), home.join("share/elmersolver/lib"), home.join("stripped_gfortran/bin")];
    path.extend(std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()));
    let out = std::process::Command::new(exe)
        .args(args)
        .current_dir(dir)
        .env("PATH", std::env::join_paths(path).unwrap())
        .env("ELMER_HOME", &home)
        .env("ELMER_LIB", home.join("share/elmersolver/lib"))
        .stdin(std::process::Stdio::null())
        .output()
        .unwrap_or_else(|e| panic!("{}: {e}", exe.display()));
    let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    assert!(out.status.success() && !text.contains("ERROR::"), "{}\n{text}", exe.display());
    text
}

fn program(name: &str) -> PathBuf {
    let home = PathBuf::from(std::env::var("ELMER").expect("ELMER: the folder that has bin/ElmerSolver"));
    home.join("bin").join(format!("{name}{}", std::env::consts::EXE_SUFFIX))
}

/// Solves `board` by our map at `cell_mm` and by Elmer on the same cells, the insulation cut into `nz` bricks (0: where our
/// planes of nodes lie).
fn check(board: &Board, sources: &[HeatSource], copper_um: f64, cell_mm: f64, nz: usize, name: &str) -> Check {
    let spec = ThermalSpec { cell_mm, ..Default::default() };
    let m = model(board, copper_um, cell_mm).unwrap();
    assert!(m.layers.len() > 1 && board.layer_table().is_none(), "two layers or more, evenly spaced");
    let mut rise = vec![];
    let (rise_all, air, under, _, _) = solve_with_parts(board, &m, sources, &[], &spec, &mut rise);
    let (ours, _) = map_of(board, &m, sources, &[], &spec);
    let (w, h, nl) = (m.grid.w, m.grid.h, m.layers.len());
    let area = (m.grid.d * 1e-3).powi(2);
    // the heat into each cell, as our junctions give it
    let mut heat = vec![0.0; m.nodes()];
    for (e, (s, cells)) in sources.iter().zip(&under).enumerate() {
        for (n, f) in cells {
            heat[*n] += f / s.theta_jc.max(1e-3) * (rise_all[m.nodes() + e] - rise_all[*n]);
        }
    }
    // each cell's copper share and barrels, back from the capacities and the edges through the board
    let gap = BOARD_MM * 1e-3 / (nl - 1) as f64;
    let t_cu = copper_um * 1e-6;
    // (the sheets from the top down; the FR-4 that goes with a sheet is half of the way to each neighbour)
    let mut order: Vec<usize> = (0..m.depth.len()).collect();
    order.sort_by(|a, b| m.depth[*a].total_cmp(&m.depth[*b]));
    let way = |a: usize, b: usize| (m.depth[a] - m.depth[b]).abs();
    let t_fr4: Vec<f64> = (0..nl).map(|l| order.windows(2).filter(|p| p.contains(&l)).map(|p| way(p[0], p[1]) / 2.0).sum()).collect();
    let share = |n: usize| ((m.cap[n] / area - t_fr4[m.cell_of[n].0] * RHO_C_FR4) / (t_cu * RHO_C_CU)).clamp(0.0, 1.0);
    let mut through: BTreeMap<(usize, usize), f64> = BTreeMap::new();
    for &(a, b, g) in &m.edges {
        let ((la, ca), (lb, cb)) = (m.cell_of[a], m.cell_of[b]);
        // (the way down from each copper layer; further planes have the same)
        if la != lb && ca == cb {
            let top = if m.depth[la] < m.depth[lb] { la } else { lb };
            if top < nl {
                through.insert((top, ca), g * way(la, lb) / area);
            }
        }
    }
    // the bricks from the bottom up: (copper layer or insulation under layer l, z from, z to); layer 0 is the top
    let mut slabs: Vec<(bool, usize, f64)> = vec![];
    for l in (0..nl).rev() {
        slabs.push((true, l, t_cu));
        if l > 0 {
            if nz > 0 {
                slabs.extend((0..nz).map(|_| (false, l - 1, gap / nz as f64)));
            } else {
                let inside = order.windows(2).filter(|p| m.depth[p[0]] >= m.depth[l - 1] && m.depth[p[1]] <= m.depth[l]);
                slabs.extend(inside.rev().map(|p| (false, l - 1, way(p[0], p[1]))));
            }
        }
    }
    let mut z = vec![0.0];
    for s in &slabs {
        z.push(z[z.len() - 1] + s.2);
    }
    // the corners in use, numbered
    let corner = |i: usize, j: usize, k: usize| k * (w + 1) * (h + 1) + j * (w + 1) + i;
    let mut number = vec![0usize; (w + 1) * (h + 1) * z.len()];
    let cells: Vec<usize> = (0..w * h).filter(|c| m.grid.inside[*c]).collect();
    for k in 0..z.len() {
        for &c in &cells {
            for (di, dj) in [(0, 0), (1, 0), (1, 1), (0, 1)] {
                number[corner(c % w + di, c / w + dj, k)] = 1;
            }
        }
    }
    let mut nodes = String::new();
    let mut count = 0;
    for k in 0..z.len() {
        for j in 0..=h {
            for i in 0..=w {
                let c = corner(i, j, k);
                if number[c] > 0 {
                    count += 1;
                    number[c] = count;
                    let _ = writeln!(nodes, "{count} -1 {:.9} {:.9} {:.9}", i as f64 * m.grid.d * 1e-3, j as f64 * m.grid.d * 1e-3, z[k]);
                }
            }
        }
    }
    let ring = |c: usize, k: usize| [(0, 0), (1, 0), (1, 1), (0, 1)].map(|(di, dj)| number[corner(c % w + di, c / w + dj, k)]);
    // one material for each pair of conductivities (along, through)
    let mut bodies: BTreeMap<(i64, i64), usize> = BTreeMap::new();
    let (mut elements, mut values, mut n_el) = (String::new(), vec![], 0);
    let mut first = vec![0; slabs.len()];
    for (k, &(copper, l, _)) in slabs.iter().enumerate() {
        first[k] = n_el + 1;
        for &c in &cells {
            let (kxy, kz, q) = if copper {
                let n = m.node[l * w * h + c];
                let f = share(n);
                (f * K_CU + (1.0 - f) * K_FR4_PLANE, K_CU, heat[n] / (area * t_cu))
            } else {
                (K_FR4_PLANE, through[&(l, c)], 0.0)
            };
            let next = bodies.len() + 1;
            let b = *bodies.entry(((kxy * 1e6).round() as i64, (kz * 1e6).round() as i64)).or_insert(next);
            n_el += 1;
            let (lo, hi) = (ring(c, k), ring(c, k + 1));
            let _ = writeln!(elements, "{n_el} {b} 808 {} {} {} {} {} {} {} {}", lo[0], lo[1], lo[2], lo[3], hi[0], hi[1], hi[2], hi[3]);
            values.push(q);
        }
    }
    let (mut boundary, mut n_b) = (String::new(), 0);
    let mut faces = vec![];
    for (id, l, slab, k) in [(1, nl - 1, 0, 0), (2, 0, slabs.len() - 1, z.len() - 1)] {
        for (x, &c) in cells.iter().enumerate() {
            n_b += 1;
            let r = ring(c, k);
            let _ = writeln!(boundary, "{n_b} {id} {} 0 404 {} {} {} {}", first[slab] + x, r[0], r[1], r[2], r[3]);
            let g = air[m.node[l * w * h + c]] / area;
            values.push(g);
            faces.push((r, g));
        }
    }
    let dir = std::env::temp_dir().join("ccad_elmer").join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("board")).unwrap();
    let write = |f: &str, t: &str| std::fs::write(dir.join(f), t).unwrap();
    write("board/mesh.header", &format!("{count} {n_el} {n_b}\n2\n808 {n_el}\n404 {n_b}\n"));
    write("board/mesh.nodes", &nodes);
    write("board/mesh.elements", &elements);
    write("board/mesh.boundary", &boundary);
    let mut v = format!("{}\n", values.len());
    values.iter().for_each(|x| { let _ = writeln!(v, "{x:.12e}"); });
    write("values.dat", &v);
    write("lookup.F90", LOOKUP);
    let mut sif = String::from("Header\n  Mesh DB \".\" \"board\"\nEnd\nSimulation\n  Max Output Level = 4\n  Coordinate System = Cartesian 3D\n  Simulation Type = Steady\n  Steady State Max Iterations = 1\n  Output File = \"out.result\"\nEnd\n");
    for ((kxy, kz), b) in &bodies {
        let (kxy, kz) = (*kxy as f64 * 1e-6, *kz as f64 * 1e-6);
        let _ = write!(sif, "Body {b}\n  Equation = 1\n  Material = {b}\n  Body Force = 1\nEnd\nMaterial {b}\n  Density = 1.0\n  Heat Conductivity(3,3) = Real {kxy} 0 0 0 {kxy} 0 0 0 {kz}\nEnd\n");
    }
    sif.push_str("Equation 1\n  Active Solvers(1) = 1\nEnd\nBody Force 1\n  Heat Source = Variable Coordinate 1\n    Real Procedure \"lookup\" \"Value\"\nEnd\nSolver 1\n  Equation = Heat Equation\n  Procedure = \"HeatSolve\" \"HeatSolver\"\n  Variable = Temperature\n  Stabilize = False\n  Nonlinear System Max Iterations = 1\n  Linear System Solver = Iterative\n  Linear System Iterative Method = BiCGStab\n  Linear System Preconditioning = ILU1\n  Linear System Max Iterations = 20000\n  Linear System Convergence Tolerance = 1.0e-11\n  Linear System Abort Not Converged = True\n  Linear System Residual Output = 0\nEnd\n");
    sif.push_str("Boundary Condition 1\n  Target Boundaries(2) = 1 2\n  Heat Transfer Coefficient = Variable Coordinate 1\n    Real Procedure \"lookup\" \"Value\"\n  External Temperature = 0.0\nEnd\n");
    write("case.sif", &sif);
    write("ELMERSOLVER_STARTINFO", "case.sif\n1\n");
    // (`elmerf90` calls the Fortran compiler of the computer Elmer was built on; the Windows package brings one along)
    let home = program("").parent().and_then(Path::parent).unwrap().to_path_buf();
    if cfg!(windows) {
        let (include, lib, main) = (format!("-I{}", home.join("share/elmersolver/include").display()), format!("-L{}", home.join("share/elmersolver/lib").display()), format!("-L{}", home.join("bin").display()));
        run(&home.join("stripped_gfortran/bin/x86_64-w64-mingw32-gfortran.exe"), &["-o", "lookup.dll", "lookup.F90", "-O2", "-shared", "-fallow-argument-mismatch", &include, &lib, &main, "-lelmersolver"], &dir);
    } else {
        run(&program("elmerf90"), &["-o", "lookup.so", "lookup.F90"], &dir);
    }
    run(&program("ElmerSolver"), &["case.sif"], &dir);
    let found = [dir.join("out.result"), dir.join("board/out.result")].into_iter().find(|p| p.exists()).expect("Elmer's result");
    let temp = read_result(&std::fs::read_to_string(found).unwrap(), count);
    let mean = |ns: &[usize]| ns.iter().map(|n| temp[n - 1]).sum::<f64>() / ns.len() as f64;
    let mut elmer = vec![vec![f64::NAN; w * h]; nl];
    for (k, &(copper, l, _)) in slabs.iter().enumerate() {
        if copper {
            for &c in &cells {
                elmer[l][c] = spec.ambient_c + mean(&[ring(c, k), ring(c, k + 1)].concat());
            }
        }
    }
    let pads = under.iter().map(|cells| cells.iter().map(|(n, f)| { let (l, c) = m.cell_of[*n]; f * elmer[l][c] }).sum()).collect();
    Check { ours, bricks: n_el, heat: heat.iter().sum(), lost: faces.iter().map(|(r, g)| mean(r) * g * area).sum(), elmer, pads }
}

/// The temperature of each mesh node from an ASCII result file: the last block of the variable. The permutation written before it is how
/// Elmer numbered its unknowns; the values themselves are in the order of the nodes.
fn read_result(text: &str, count: usize) -> Vec<f64> {
    let lines: Vec<&str> = text.lines().map(str::trim).collect();
    let at = lines.iter().rposition(|l| l.eq_ignore_ascii_case("temperature")).expect("a temperature in the result");
    let head = lines[at + 1];
    let n: usize = if head.contains("use previous") { 0 } else { head.trim_start_matches("Perm:").split_whitespace().next().unwrap().parse().unwrap() };
    lines[at + 2 + n..][..count].iter().map(|l| l.parse().unwrap()).collect()
}

fn report(what: &str, c: &Check) {
    // what goes in comes out: the files were read as they were meant
    assert!((c.heat - c.lost).abs() < 1e-3 * c.heat, "{what}: {} W in, {} W out", c.heat, c.lost);
    let a = c.ours.ambient_c;
    let mut worst = (0.0f64, 0.0, 0.0);
    let (mut sum, mut n) = (0.0, 0);
    let mut top = 0.0f64;
    for (o, e) in c.ours.temp.iter().zip(&c.elmer) {
        for (o, e) in o.iter().zip(e).filter(|(o, _)| o.is_finite()) {
            if (o - e).abs() > worst.0 {
                worst = ((o - e).abs(), o - a, e - a);
            }
            sum += (o - e).powi(2);
            n += 1;
            top = top.max(e - a);
        }
    }
    let ours = c.ours.temp.iter().flatten().filter(|t| t.is_finite()).fold(0.0f64, |m, t| m.max(t - a));
    eprintln!("ELMER {what}: {} cells at {:.2} mm, {} bricks; heat {:.4} W, lost {:.4} W", c.ours.grid.inside.iter().filter(|x| **x).count(), c.ours.grid.d, c.bricks, c.heat, c.lost);
    eprintln!("ELMER   hottest {ours:.2} K / Elmer {top:.2} K; cells rms {:.3} K, most {:.3} K (where {:.2} / {:.2})", (sum / f64::from(n)).sqrt(), worst.0, worst.1, worst.2);
    let mut parts: Vec<(&PartHeat, f64)> = c.ours.parts.iter().zip(c.pads.iter().copied()).collect();
    parts.sort_by(|x, y| y.0.pad_temp.total_cmp(&x.0.pad_temp));
    for (p, e) in parts.iter().take(4) {
        eprintln!("ELMER   {} pads {:.2} K / Elmer {:.2} K ({:+.1} %)", p.refdes, p.pad_temp - a, e - a, 100.0 * ((p.pad_temp - a) / (e - a) - 1.0));
    }
}

/// A 5 x 5 mm package with a 3.3 mm heat pad, 1 W, on a 50 mm square board: `vias` through the pad to a plane on the bottom.
fn heat_pad_board(vias: usize) -> Board {
    let mut b = Board::new("t", 50.0, 50.0);
    let mut p = Pad::new(Point::new(25.0, 25.0), PadShape::Rect { w: 3.3, h: 3.3 }, None, Side::Top);
    (p.refdes, p.pin, p.net) = ("U1".into(), "EP".into(), "GND".into());
    b.pads.push(p);
    for k in 0..vias * vias {
        let at = |i: usize| 25.0 + (i as f64 - (vias as f64 - 1.0) / 2.0) * 1.0;
        b.vias.push(crate::model::Via { pos: Point::new(at(k % vias), at(k / vias)), diameter: 0.6, drill: 0.3, net: "GND".into() });
    }
    let e = 0.5;
    b.zones.push(crate::model::Zone::new("GND", Side::Bottom, vec![Point::new(e, e), Point::new(50.0 - e, e), Point::new(50.0 - e, 50.0 - e), Point::new(e, 50.0 - e)]));
    b
}

#[test]
#[ignore = "needs Elmer FEM (ELMER=<folder>)"]
fn the_map_agrees_with_elmer() {
    let one = |r: &str| vec![HeatSource { refdes: r.into(), power: 1.0, theta_jc: 5.0, ..Default::default() }];
    let sample: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(format!("{}/../../docs/examples/mixed_signal.ccproj", env!("CARGO_MANIFEST_DIR"))).unwrap()).unwrap();
    let real: Board = serde_json::from_value(if let Some(d) = sample.get("designs") { d[0]["board"].clone() } else { sample["board"].clone() }).unwrap();
    let parts: Vec<HeatSource> = real
        .parts
        .iter()
        .map(|p| HeatSource::new(&p.refdes, if real.pads.iter().filter(|x| x.refdes == p.refdes).count() > 4 { 0.3 } else { 0.05 }, 120.0, 10.0, 0.0))
        .collect();
    let cases = [
        ("sot223_bare", super::datasheet::sot223_board(0.0), one("Q1")),
        ("sot223_1in2", super::datasheet::sot223_board(645.16), one("Q1")),
        ("heat_pad", heat_pad_board(0), one("U1")),
        ("heat_pad_9_vias", heat_pad_board(3), one("U1")),
        ("mixed_signal", real, parts),
    ];
    // (`ELMER_STUDY`: how the answer for the lone heat pad moves with the cells and the bricks)
    if std::env::var("ELMER_STUDY").is_ok() {
        let (_, b, src) = &cases[2];
        for (cell, nz) in [(0.25, 1), (0.25, 2), (0.25, 12), (0.5, 6), (0.166, 6)] {
            report(&format!("heat_pad {cell} mm, {nz} bricks"), &check(b, src, 35.0, cell, nz, "study"));
        }
        return;
    }
    for (name, b, src) in cases {
        // the same cells, the insulation cut where our planes lie: the same model, so only the way of solving differs
        report(&format!("{name} same cells"), &check(&b, &src, 35.0, 0.5, 0, name));
        // finer cells and the insulation as a solid: what the coarse cells and the few planes leave out
        report(&format!("{name} solid"), &check(&b, &src, 35.0, 0.25, 6, name));
    }
}
